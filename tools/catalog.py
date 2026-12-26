"""Refresh Ruzoid's normalized identifiers and scalar facts from a stock client.

Only maintainers changing the reference build need this tool. It never runs
a game, loads a mod, executes client code or reads a dedicated server.
"""

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass, field
import hashlib
import io
import json
import mmap
from pathlib import Path
import re
import struct
import xml.etree.ElementTree as ET


ROOT = Path(__file__).resolve().parents[1]
SNAPSHOT = ROOT / "crates/server/catalog.tsv"
LAYERS = [
    (1, "newtiledefinitions"),
    (2, "tiledefinitions_erosion"),
    (4, "tiledefinitions_overlays"),
    (5, "tiledefinitions_b42chunkcaching"),
    (-1, "tiledefinitions_noiseworks.patch"),
    (6, "jumbo_trees_big"),
    (8, "jumbo_trees"),
]


def check(condition, message):
    """Stop before publication on malformed or unsupported evidence."""
    if not condition:
        raise ValueError(message)


def text(path):
    """Read a bounded UTF-8 input without changing the source."""
    check(path.stat().st_size <= 32 << 20, f"oversized file: {path.name}")
    return path.read_text(encoding="utf-8-sig")


def version(client, reference):
    """Match both the Steam client manifest and reference to the project target."""
    notes = text(ROOT / "docs/protocol/VERSION.md")
    target = re.search(r"\*\*Build ([\d.]+)\*\*", notes)[1]
    build = re.search(r"app 108600 \| Build ID .(\d+)", notes)[1]
    core = text(reference / "zombie/core/Core.java")
    match = re.search(r'gameVersion = new GameVersion\((\d+), (\d+), (\d+), ""\)', core)
    check(match and ".".join(match.groups()) == target, "reference version mismatch")
    manifest = text(client.parent.parent / "appmanifest_108600.acf")
    for key, value in [("appid", "108600"), ("buildid", build), ("installdir", client.name)]:
        check(re.search(fr'"{key}"\s+"{re.escape(value)}"', manifest), f"wrong client {key}")
    check(client.name == "ProjectZomboid", "expected the Steam client directory")
    return target, int(build)


@dataclass
class Block:
    """Direct assignments and child declarations in one source-ordered sequence."""

    label: str
    elements: list = field(default_factory=list)

    @property
    def values(self):
        """Return the direct assignments in source order without any nested fields."""
        return [v for v in self.elements if isinstance(v, tuple)]

    @property
    def children(self):
        """Return the nested blocks without changing their relative positions."""
        return [v for v in self.elements if isinstance(v, Block)]

    def fields(self):
        """Return the last assignment to each direct key."""
        return {k: v for k, v in self.values}

    def named(self, label):
        """Select child declarations by the first word of their header."""
        return [c for c in self.children if c.label.split(maxsplit=1)[:1] == [label]]


def parse(source):
    """Separate balanced declarations after removing block comments."""
    # A template selector ending in slash-star before its comma is a value.
    selector = r"\btemplate\s*=\s*[\w.]+\s*/\s*(?:area|part|passenger|wheel)\s*/\*(?=\s*,)"

    def uncomment(match):
        """Keep a whole-list selector and reject a comment missing its terminator."""
        check(match[2] is None, "unterminated comment")
        return match[1] or ""

    source = re.sub(fr"({selector})|/\*.*?\*/|(/\*)", uncomment, source, flags=re.S)
    stack = [Block("")]
    for part in re.finditer(r"([^{}]*)([{}])", source):
        data, mark = part.groups()
        if mark == "{":
            data, _, label = data.rpartition(",")
        for entry in data.split(","):
            key, eq, value = entry.partition("=")
            if eq:
                stack[-1].elements.append((key.strip(), value.strip()))
        if mark == "{":
            check(len(stack) < 64, "excessive block depth")
            child = Block(" ".join(label.split()))
            stack[-1].elements.append(child)
            stack.append(child)
        else:
            check(len(stack) > 1, "unexpected closing brace")
            stack.pop()
    check(len(stack) == 1, "unclosed declaration")
    return stack[0].children


def scalar(value):
    """Keep only declared numbers and booleans unless a key is explicitly selected."""
    if value.lower() in ("true", "false"):
        return value.lower() == "true"
    if re.fullmatch(r"-?\d+", value):
        return int(value)
    if re.fullmatch(r"-?(?:\d+\.\d*|\.\d+)", value):
        return float(value)
    return None


def identifiers(value):
    """Split a semicolon-delimited list without synthesizing absent entries."""
    return [s.strip() for s in value.split(";") if s.strip()]


def attributes(block, keys):
    """Project direct scalar properties and whitelisted reference names."""
    result = {}
    for key, value in block.values:
        number = scalar(value)
        if key in keys:
            result[key] = value
        elif number is not None and re.fullmatch(r"\w+", key):
            result[key] = number
    return result


def plain_weight(block, props):
    """Return integral thousandths only for reviewed, pristine ComboItem layouts.

    Check the full declaration before dropping unexported strings. Even a
    callback or model choice absent from the compact catalog can require
    additional saved state. New properties therefore require another review.
    """
    if (props.get("ItemType") != "base:normal" or block.children
            or block.label == "item Animal_Item_Dummy"
            or props.get("DisplayCategory") not in {
                "Material", "Tool", "Junk", "Cooking", "Gardening", "Electronics",
                "Ammo", "FirstAid", "Household", "Camping", "Fishing", "Sports", "Instrument"}):
        return None
    fields = block.fields()
    if not fields.keys() <= {
            "DisplayCategory", "ItemType", "Weight", "Tags", "ConditionMax", "MetalValue",
            "FireFuelRatio", "ConditionLowerChanceOneIn", "AlwaysWelcomeGift", "SurvivalGear",
            "Medical", "count", "Packaged", "BandagePower", "CanBandage", "ReplaceOnUse",
            "FabricType", "FishingLure", "PlaceOneSound", "WorldStaticModel", "ItemAfterCleaning",
            "BreakSound", "DigType", "Tooltip", "Researchablerecipes", "PlaceMultipleSound",
            "DoubleClickRecipe", "StaticModel", "Icon"}:
        return None
    raw = fields.get("Weight", "")
    if not re.fullmatch(r"\d+(?:\.\d{1,3})?", raw):
        return None
    units, _, fraction = raw.partition(".")
    weight = int(units) * 1000 + int(fraction.ljust(3, "0"))
    return weight if 0 < weight <= 15000 else None


def item(block):
    """Keep gameplay scalars, type links, tags and nested fluid capacity."""
    props = attributes(block, {
        "ItemType", "DisplayCategory", "BodyLocation", "ClothingItem", "CanBeEquipped",
        "AmmoType", "AmmoBox", "MagazineType", "WorldObjectSprite", "AttachmentType",
        "ReplaceOnDeplete", "ReplaceOnUse", "FoodType", "FabricType", "WeaponSprite",
        "SkillTrained", "ScaleWorldIcon", "SwingAnim", "FireMode", "PartType",
    })
    for key in ("Tags", "Categories", "LearnedRecipes", "BloodLocation"):
        if key in block.fields():
            props[key] = identifiers(block.fields()[key])
    for child in block.children:
        if child.label == "component FluidContainer":
            props["FluidContainer"] = attributes(child, set())
    check("ItemType" in props and not props.get("Obsolete"), f"review {block.label}")
    check("plainWeightMilli" not in props, f"reserved property on {block.label}")
    if (weight := plain_weight(block, props)) is not None:
        props["plainWeightMilli"] = weight
    return props


def character(block, name, key):
    """Extract costs, exclusions, grants and skill boosts without UI text."""
    fields = block.fields()
    check(fields[key] == name, f"character key mismatch: {name}")
    props = {"Cost": int(fields["Cost"])}
    for k in ("IsProfessionTrait", "DisabledInMultiplayer"):
        if k in fields:
            check(fields[k].lower() in ("true", "false"), f"bad flag {name}")
            props[k] = scalar(fields[k])
    for k in ("MutuallyExclusiveTraits", "GrantedTraits", "GrantedRecipes"):
        if k in fields:
            props[k] = identifiers(fields[k])
    if "XPBoosts" in fields:
        props["XPBoosts"] = {k.strip(): int(v) for k, v in
                             (s.split("=") for s in identifiers(fields["XPBoosts"]))}
    return props


def java_bucket(key, size):
    """Compute Java string-map iteration buckets for ASCII overlay identifiers."""
    check(key.isascii(), "review non-ASCII style")
    h = 0
    for char in key:
        h = (31 * h + ord(char)) & 0xFFFFFFFF
    return (h ^ (h >> 16)) & (size - 1)


def sprite(block, name, overlay):
    """Derive the two component versions specified in the RequestData notes."""
    styles = {}
    parts = [name, "true"]
    tiles = set()
    if overlay:
        for style in block.named("style"):
            for progress in style.named("progress"):
                key = style.label.split()[1] + "_" + progress.label.split()[1]
                check(key not in styles, f"duplicate overlay style {key}")
                styles[key] = progress
    else:
        styles[""] = block
    size = 16
    while len(styles) > size * 3 // 4:
        size *= 2
    for key in sorted(styles, key=lambda k: java_bucket(k, size)):
        if overlay:
            parts.extend([key, "0"])
        order = ["N", "SINGLE", "W", "S", "E", "N_OPEN", "W_OPEN"]
        faces = styles[key].named("face")
        check(faces, f"missing sprite faces: {name}")
        for face in sorted(faces, key=lambda f: order.index(f.label.split()[1])):
            layers = face.named("layer")
            parts.extend([face.label.split()[1], str(len(layers))])
            for layer in layers:
                rows = [v.split() for k, v in layer.values if k == "row"]
                parts.append(str(len(rows)))
                for row in rows:
                    parts.append(str(len(row)))
                    for tile in row:
                        if tile in ("true", "false"):
                            parts.extend(["true", tile])
                        else:
                            tiles.add(tile)
                            parts.extend([tile, "falsetrue"])
    digest = hashlib.sha256("".join(parts).encode()).digest()
    return {"version": int.from_bytes(digest[:8], "little", signed=True), "tiles": sorted(tiles)}



def transport(blocks, rows):
    """Preserve first declaration order for parts and seats in existing component arrays."""
    def resolve(name, visited):
        """Expand template inclusions where they occur, retaining each named slot once."""
        check(name not in visited, f"recursive vehicle template {name}")
        check(name in blocks, f"missing vehicle template {name}")
        block = blocks[name]
        props = {}
        # Dictionary updates retain the first position of a repeated component.
        groups = defaultdict(dict)
        templates = []
        for element in block.elements:
            if isinstance(element, Block):
                kind, _, key = element.label.partition(" ")
                if kind in ("part", "passenger", "wheel", "attachment", "area") and key and "*" not in key:
                    groups[kind][key] = None
                    rows["vehicle_" + kind][key] = {}
                continue
            key, value = element
            if key not in ("template!", "template"):
                continue
            reference, *selector = [s.strip() for s in value.split("/")]
            templates.append(value)
            inherited, components = resolve("template vehicle " + reference, visited | {name})
            if key == "template!":
                check(not selector, f"unexpected inline template selector {value}")
                props.update(inherited)
            if selector:
                check(len(selector) == 2 and selector[0] in ("part", "passenger", "area", "wheel"),
                      f"invalid vehicle template selector {value}")
                kind, target = selector
                if target != "*":
                    check(target in components[kind], f"unresolved vehicle template selector {value}")
                    groups[kind][target] = None
                    continue
                groups[kind].update(components[kind])
            else:
                for kind, members in components.items():
                    groups[kind].update(members)
        props.update(attributes(block, {"engineRPMType", "engineSound"}))
        if templates:
            props["templates"] = templates
        return props, groups

    for name in sorted(blocks):
        props, groups = resolve(name, set())
        kind, key = name.split(" ", 1)
        for group, values in groups.items():
            props[group] = list(values) if group in ("part", "passenger") else sorted(values)
        rows[kind][key] = props


def scripts(media, rows, audit):
    """Resolve Base scripts in load order, retaining the final definition of a name."""
    vehicles = {}
    folder = media / "scripts"
    files = sorted(folder.rglob("*.txt"), key=lambda p: (
        not p.name.lower().startswith("template_"), p.relative_to(folder).as_posix().lower()))
    audit["script_files"] = len(files)
    for path in files:
        for module in parse(text(path)):
            check(module.label == "module Base", f"unexpected module: {path.name}")
            for block in module.children:
                kind, _, name = block.label.partition(" ")
                check(kind and name, f"unnamed declaration in {path.name}")
                props = {}
                if kind == "item":
                    props = item(block)
                    name = "Base." + name
                elif kind == "entity":
                    props = attributes(block, set())
                    for child in block.children:
                        if child.label in ("component SpriteConfig", "component SpriteOverlayConfig"):
                            overlay = child.label.endswith("OverlayConfig")
                            group = "sprite_overlay" if overlay else "sprite_config"
                            rows[group][name] = sprite(child, name, overlay)
                        if child.label == "component CraftRecipe":
                            props.update(attributes(child, {"SkillRequired", "category", "xpAward"}))
                    name = "Base." + name
                elif kind in ("character_trait_definition", "character_profession_definition"):
                    kind = kind.removesuffix("_definition")
                    props = character(block, name, "CharacterTrait" if kind.endswith("trait")
                                      else "CharacterProfession")
                elif kind in ("craftRecipe", "evolvedrecipe", "vehicle", "timedAction", "energy"):
                    props = attributes(block, {"BaseItem", "ResultItem", "SkillRequired", "category",
                                               "xpAward", "timedAction", "metabolics", "MetaRecipe"})
                elif kind == "animationsMesh":
                    props["meshFile"] = block.fields()["meshFile"]
                elif kind == "fluid":
                    for child in block.children:
                        props.update(attributes(child, set()))
                elif kind == "fixing":
                    props = attributes(block, {"Require"})
                if kind == "vehicle" or block.label.startswith("template vehicle "):
                    vehicles[block.label] = block
                if name in rows[kind]:
                    audit["overrides_" + kind] += 1
                rows[kind][name] = props
    transport(vehicles, rows)


def registries(reference, rows, ids):
    """Read declared resource keys and perk constants, never method bodies as data."""
    files = defaultdict(list)
    for path in reference.rglob("*.java"):
        files[path.stem].append(path)

    files["GameMode"] = [reference / "zombie/core/GameMode.java"]

    def source(cls):
        check(len(files[cls]) == 1, f"ambiguous or missing class {cls}")
        return text(files[cls][0])

    def literal(token):
        if token.startswith('"'):
            return token[1:-1]
        cls, member = token.split(".")
        found = re.search(fr'String {member} = "([^"]+)"', source(cls))
        check(found, f"unresolved resource key {token}")
        return found[1]

    declarations = re.findall(r'Registry<(\w+)> [A-Z_]+ = register\("([^"]+)"',
                              source("Registries"))
    for cls, kind in declarations:
        content = source(cls)
        names = set()
        for line in content.splitlines():
            if f"static final {cls} " not in line or 'new SoundKey("")' in line:
                continue
            match = re.search(r'= registerBase\(("[^"]+"|[\w.]+)[,)]', line)
            check(match, f"review registry declaration: {cls}")
            name = "base:" + literal(match[1]).lower()
            check(name not in names, f"duplicate {kind} {name}")
            names.add(name)
        if kind in ("character_trait", "character_profession"):
            check(names == rows[kind].keys(), f"{kind} keys differ: {names ^ rows[kind].keys()}")
        else:
            rows[kind] = {name: {} for name in names}

    for cls, kind in (("IsoFlagType", "tile_flag"), ("IsoObjectType", "object_type")):
        for name, value in re.findall(r"^\s+(\w+)\((\d+)\)[,;]", source(cls), re.M):
            if name != "MAX":
                rows[kind][name] = {}
                ids[kind, name] = int(value)

    for cls, kind in [("BodyPartType", "body_part"), ("BloodBodyPartType", "blood_body_part"),
                      ("BloodClothingType", "blood_clothing"), ("WeaponType", "weapon_type"),
                      ("AttackType", "attack_type"), ("HitReaction", "hit_reaction")]:
        body = source(cls).split("public enum " + cls)[1].split(";")[0]
        for name, args in re.findall(r"^    (\w+)\((.*)\)[,]?$", body, re.M):
            if name == "MAX":
                continue
            props = {}
            if cls == "BloodClothingType":
                props["parts"] = re.findall(r"BloodBodyPartType\.(\w+)", args)
            elif cls == "BodyPartType":
                props["bandages"] = re.findall(r'"(Base\.Bandage_\w+)"', args)
            rows[kind][name] = props

    for entry in source("CharacterStat").splitlines():
        if "static final CharacterStat " in entry:
            match = re.search(r'= register\(([^,]+), (-?[\d.]+)f, (-?[\d.]+)f, (-?[\d.]+)f\);', entry)
            check(match, "review character stat fields")
            rows["character_stat"][literal(match[1])] = {
                "min": float(match[2]), "max": float(match[3]), "default": float(match[4])}

    for path in (reference / "zombie/erosion/categories").glob("*.java"):
        # StreetCracks registers the grass object, not its separate crack overlay.
        pattern = r'new (?:PlantInit|TreeInit|BushInit|ErosionObj(?:Overlay)?Sprites)\((?:(?:this|\d+), )?"([^"]+)"'
        for name in re.findall(pattern, text(path)):
            if name != "StreeCracks":
                rows["erosion"][name] = {"category": path.stem}


    perks = source("PerkFactory")
    slots = re.findall(r'public static final Perk \w+ = new Perk\("(\w+)"\)', perks)
    check(slots[0] == "None" and slots[-1] == "MAX", "review perk slots")
    for slot, name in enumerate(slots):
        ids["perk", name] = slot
        rows["perk"][name] = {"role": "sentinel" if name in ("None", "MAX") else "inactive"}
    multiplier = float(re.search(r"PERK_XP_REQ_MULTIPLIER = ([\d.]+)f", perks)[1])
    constants = {"WinError.ERROR_ENCRYPTION_FAILED": "6000",
                 "GameTime.MILLISECONDS_PER_MINUTE": "60000"}
    for entry in re.findall(r"AddPerk\(Perks\.(\w+), ([^;]+)\);", perks):
        name, args = entry
        fields = args.split(", ")[1:]
        parent = fields.pop(0).removeprefix("Perks.") if fields[0].startswith("Perks.") else None
        passive = fields[-1] == "true"
        if passive:
            fields.pop()
        check(name in slots and len(fields) == 10, f"review perk {name}")
        props = {"role": "skill" if parent else "category", "passive": passive,
                 "xp": [int(int(constants.get(x, x)) * multiplier) for x in fields]}
        if parent:
            check(parent in slots, f"unknown category {parent}")
            props["parent"] = parent
        rows["perk"][name] = props


def number(stream, maximum):
    """Read a nonnegative little-endian count before entering a loop."""
    value, = struct.unpack("<i", stream.read(4))
    check(0 <= value <= maximum, "invalid count")
    return value


def line(stream):
    """Decode one bounded newline-terminated tile string."""
    data = stream.readline(4096)
    check(data.endswith(b"\n"), "truncated or oversized line")
    return data.decode().strip()


def tiles(media, rows, ids, audit):
    """Resolve sheet replacements and patches while retaining the first sprite ID."""
    folder = media / "tile_definitions"
    check({p.stem for p in folder.glob("*.tiles")} == {n for _, n in LAYERS},
          "review tile layers and loading order")
    sprites = rows["tile"]
    for layer, source in LAYERS:
        path = folder / (source + ".tiles")
        check(path.stat().st_size <= 16 << 20, "oversized tile file")
        stream = io.BytesIO(path.read_bytes())
        check(stream.read(8) == b"tdef\x01\0\0\0", "unsupported tile header")
        for _ in range(number(stream, 4096)):
            sheet = line(stream)
            line(stream)
            stream.read(8)
            index = number(stream, 4096)
            count = number(stream, 1024)
            for i in range(count):
                key = f"{sheet}_{i}"
                props = {}
                for _ in range(number(stream, 1024)):
                    prop = line(stream)
                    props[prop] = line(stream)
                if layer == -1:
                    if key in sprites:
                        sprites[key].update(props)
                        audit["patch_targets"] += 1
                    else:
                        audit["patch_without_target"] += 1
                    continue
                audit["tile_declarations"] += 1
                if key in sprites:
                    audit["overrides_tile"] += 1
                base = ((index - 1) * 1024 if layer == 1 else
                        1048576 + (layer - 2) * 262144 + (index - 1) * 512)
                ids.setdefault(("tile", key), base + i)
                sprites[key] = props
    check("jumbo_tree_01_0" not in sprites, "review generated tree sprite")
    sprites["jumbo_tree_01_0"] = {"tree": "4", "blocksight": ""}
    ids["tile", "jumbo_tree_01_0"] = 1841152
    for name, props in sprites.items():
        sheet, _, i = name.rpartition("_")
        for key in ("OpenTileOffset", "SmashedTileOffset", "GlassRemovedOffset"):
            if key in props and int(props[key]):
                target = f"{sheet}_{int(i) + int(props[key])}"
                if target in sprites:
                    props[key.removesuffix("Offset")] = target
                else:
                    audit["missing_variant"] += 1


def texture_keys(path):
    """Read only PZPK v1 directory keys, seeking past image payloads."""
    with path.open("rb") as stream:
        def name():
            return stream.read(number(stream, 4096)).decode()

        check(stream.read(8) == b"PZPK\x01\0\0\0", f"unsupported pack {path.name}")
        for _ in range(number(stream, 65536)):
            name()
            entries = number(stream, 65536)
            number(stream, 1)
            for _ in range(entries):
                yield name()
                stream.seek(32, 1)
            stream.seek(number(stream, 1 << 30), 1)
        check(stream.tell() == path.stat().st_size, f"invalid pack size {path.name}")


def placement_counts(path, names, levels):
    """Count uses of selected local sprite ordinals without exporting map positions."""
    counts = Counter()
    check(path.stat().st_size <= 64 << 20 and 1 <= levels <= 64, "invalid cell bounds")
    stream = io.BytesIO(path.read_bytes())
    check(stream.read(12) == b"LOTP\x01\0\0\0\0\x04\0\0", "unsupported lot pack")
    offsets = [struct.unpack("<ii", stream.read(8)) for _ in range(1024)]
    for offset, reserved in offsets:
        check(stream.tell() == offset and not reserved, "bad chunk offset")
        remaining = levels * 64
        while remaining:
            count, value = struct.unpack("<ii", stream.read(8))
            if count == -1:
                check(0 < value <= remaining, "invalid empty run")
                remaining -= value
            else:
                check(2 <= count <= 256, "invalid sprite stack")
                indices = struct.unpack(f"<{count - 1}i", stream.read(4 * (count - 1)))
                counts.update(names[i] for i in indices if i in names)
                remaining -= 1
    check(not stream.read(1), "trailing lot pack data")
    return counts


def map_audit(media, rows, audit):
    """Compare local tile names with cell headers without recording map geometry."""
    missing = Counter()
    placements = Counter()
    seen = set()
    for path in (media / "maps/Muldraugh, KY").glob("*.lotheader"):
        with path.open("rb") as stream:
            check(stream.read(8) == b"LOTH\x01\0\0\0", "unsupported lot header")
            audit["cells"] += 1
            local = {}
            for index in range(number(stream, 65536)):
                name = line(stream)
                if name in rows["tile"]:
                    seen.add(name)
                else:
                    missing[name] += 1
                    local[index] = name
            if local:
                width, height, bottom, top = struct.unpack("<4i", stream.read(16))
                check(width == height == 8, "unexpected lot dimensions")
                pack = path.with_name("world_" + path.stem + ".lotpack")
                placements.update(placement_counts(pack, local, top - bottom + 1))
                audit["cells_with_texture_references"] += 1
    audit["referenced_tiles"] = len(seen)
    audit["missing_header_tiles"] = len(missing)
    for name in missing:
        rows["tile_reference"][name] = {"cellHeader": True, "placements": placements[name]}
    audit["texture_placements"] = sum(placements.values())


def classify_tiles(media, rows, audit):
    """Resolve named textures separately from the numeric tile registry."""
    refs = rows["tile_reference"]
    for pack in sorted((media / "texturepacks").glob("*.pack")):
        for name in texture_keys(pack):
            if name in refs:
                refs[name].setdefault("packs", []).append(pack.name)
    for name, props in refs.items():
        check(props.get("packs"), f"unknown tile and texture {name}")
        props["status"] = "texture_only"
    audit["texture_only"] = len(refs)


def appearance(media, rows):
    """Collect appearance, animal and outfit keys without copying assets or Lua."""
    for node in ET.fromstring(text(media / "clothing/clothing.xml")):
        group = {"m_MaleOutfits": "male_outfit", "m_FemaleOutfits": "female_outfit"}[node.tag]
        rows[group][node.findtext("m_Name")] = {}
    for folder in ("clothingItems", "clothingDecals"):
        for path in (media / "clothing" / folder).glob("*.xml"):
            rows["clothing" if folder == "clothingItems" else "decal"][path.stem] = {}
    for path, group in [("hairStyles/beardStyles", "beard"), ("hairStyles/hairStyles", "hair"),
                        ("voiceStyles/voiceStyles", "voice")]:
        for node in ET.fromstring(text(media / (path + ".xml"))):
            kind = node.tag + "_hair" if group == "hair" else group
            rows[kind][node.findtext("name")] = {}
    shared = media / "lua/shared"
    zones = re.sub(r"--\[\[.*?\]\]", "", text(shared / "VehicleZoneDefinition.lua"), flags=re.S)
    for name in re.findall(r"^\s*VehicleZoneDistribution\.(\w+)\s*=", zones, re.M):
        rows["vehicle_zone"][name] = {}
    for folder in shared.rglob("TimedActions"):
        for path in folder.glob("*.lua"):
            for name in re.findall(r'^\s*\w+\s*=\s*\w+:derive\("(\w+)"\)', text(path), re.M):
                rows["action"][name] = {}


    for path in (shared / "Definitions/animal").glob("*.lua"):
        for entry in text(path).splitlines():
            match = re.match(r'^\s*AnimalDefinitions\.animals\["(\w+)"\]\s*=', entry)
            if match:
                rows["animal"][match[1]] = {}
            breed = re.match(r'^\s*AnimalDefinitions\.breeds\["(\w+)"\]\.breeds\["(\w+)"\]\s*=', entry)
            if breed:
                rows["breed"][breed[1] + "/" + breed[2]] = {}


def clip_names(path):
    """Identify animation sets by declared name, including embedded mesh clips."""
    with path.open("rb") as stream:
        if path.suffix == ".glb":
            magic, version, size, length, kind = struct.unpack("<4sIII4s", stream.read(20))
            check(magic == b"glTF" and version == 2 and kind == b"JSON"
                  and size == path.stat().st_size and length <= 16 << 20, "bad mesh metadata")
            return sorted({a["name"] for a in json.loads(stream.read(length)).get("animations", [])})
        with mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as source:
            check(source[:16] == b"xof 0303txt 0032", f"unknown animation format {path.name}")
            names = set()
            pos = source.find(b"\nAnimationSet ")
            while pos >= 0:
                start = pos + len(b"\nAnimationSet ")
                end = source.find(b"{", start, start + 512)
                check(end > start, f"bad animation name {path.name}")
                names.add(source[start:end].decode().split("|", 1)[-1].strip())
                pos = source.find(b"\nAnimationSet ", end)
            return sorted(names)


def animations(media, rows):
    """Index node, state, transition target and clip names without animation data."""
    for folder, pattern, group in (("anims_X", "*.x", "clip"), ("animsold", "*.txt", "legacy_clip")):
        directory = media / folder
        for path in directory.rglob(pattern):
            key = path.relative_to(directory).with_suffix("").as_posix()
            props = {}
            if group == "clip":
                declared = clip_names(path)
                check(declared, f"no animation set {path.name}")
                props["declared"] = declared
            rows[group][key] = props
    for name, props in rows["animationsMesh"].items():
        stem = props.pop("meshFile").removesuffix(".glb")
        check(re.fullmatch(r"[\w/ -]+", stem), f"unexpected mesh path {name}")
        matches = [p for ext in (".x", ".glb") if (p := media / "models_X" / (stem + ext)).is_file()]
        check(len(matches) == 1, f"review mesh {name}")
        props["declared"] = clip_names(matches[0])
    directory = media / "AnimSets"
    for path in directory.rglob("*.xml"):
        if not path.stat().st_size:
            continue
        node = ET.fromstring(text(path))
        if node.tag != "animNode":
            continue
        key = path.relative_to(directory).with_suffix("").as_posix()
        group, state, *inside = key.split("/")
        rows["animation_set"][group] = {}
        props = {}
        if inside:
            rows["animation_state"][group + "/" + state] = {}
        else:
            props["outsideState"] = True
        for tag, field_name in (("m_AnimName", "clips"), ("m_Target", "targets"),
                                ("m_EventName", "events")):
            values = sorted({n.text.strip() for n in node.iter(tag) if n.text and n.text.strip()})
            if values:
                props[field_name] = values
        if node.findtext("m_Name"):
            props["name"] = node.findtext("m_Name")
        rows["animation_node"][key] = props
    directory = media / "actiongroups"
    for path in sorted(directory.rglob("*.xml")):
        root = ET.fromstring(text(path))
        group, *rest = path.relative_to(directory).parts
        if len(rest) == 1:
            props = rows["action_group"].setdefault(group, {})
            if root.findtext("initial"):
                props["initial"] = root.findtext("initial")
        else:
            props = rows["action_state"].setdefault(group + "/" + rest[0], {})
        for target in root.iter("transitionTo"):
            if target.text:
                values = props.setdefault("targets", [])
                if target.text not in values:
                    values.append(target.text)


def links(rows, audit):
    """Reject broken type and character links and inventory other unresolved references."""
    for props in rows["item"].values():
        for key, target in [("ItemType", "item_type"), ("BodyLocation", "item_body_location"),
                            ("ClothingItem", "clothing")]:
            if key in props:
                check(props[key] in rows[target], f"unknown {key}: {props[key]}")
        for key, target in [("Tags", "item_tag"), ("Categories", "weapon_category")]:
            check(set(props.get(key, [])) <= rows[target].keys(), f"unknown {key}")
    for kind in ("character_trait", "character_profession"):
        for props in rows[kind].values():
            for field_name in ("MutuallyExclusiveTraits", "GrantedTraits"):
                check(set(props.get(field_name, [])) <= rows["character_trait"].keys(),
                      f"invalid {field_name} reference")
            for name in props.get("XPBoosts", {}):
                check(rows["perk"][name]["role"] == "skill", f"invalid boost: {name}")
    for group in ("sprite_config", "sprite_overlay"):
        for name, props in rows[group].items():
            check("Base." + name in rows["entity"], f"orphan component {name}")
            for tile in props["tiles"]:
                if tile not in rows["tile"]:
                    rows["tile_reference"].setdefault(tile, {})[group] = True
    clips = {key for kind in ("clip", "animationsMesh")
             for props in rows[kind].values() for key in props["declared"]}
    clips.update(rows["animation"])
    stems = {name.split("/")[-1].lower() for name in rows["clip"]}
    references = defaultdict(list)
    for node, props in rows["animation_node"].items():
        for name in props.get("clips", []):
            if name not in clips:
                references[name].append(node)
    audit["unmatched_clip_stems"] = sum(k.lower() not in stems for k in references)
    rows["clip_reference"] = {}
    for name, nodes in references.items():
        active = any(not rows["animation_node"][n].get("outsideState") for n in nodes)
        status = "missing_declaration" if active else "outside_state"
        rows["clip_reference"][name] = {"nodes": sorted(nodes), "status": status}
        audit[status] += 1


def snapshot(path):
    """Validate the normalized snapshot before using its append-only ID ledger."""
    header, data = text(path).split("\n", 1)
    group, target, build, metadata = header.split("\t")
    meta = json.loads(metadata)
    check(group == "build" and build.isdigit() and target, "invalid version record")
    check(hashlib.sha256(data.encode()).hexdigest() == meta["sha256"], "snapshot digest mismatch")
    records = {}
    world = set()
    counts = Counter()
    for entry in data.splitlines():
        kind, key, number, attrs = entry.split("\t")
        check((kind, key) not in records, f"duplicate {kind} {key}")
        counts[kind] += 1
        if kind.removeprefix("retired_") in ("item", "entity"):
            check(int(number) not in world, f"duplicate world ID {number}")
            world.add(int(number))
        records[kind, key] = (int(number) if number else None, json.loads(attrs))
    check(counts == meta["counts"], "snapshot count mismatch")
    check(world and world == set(range(len(world))), "missing world ID")
    return records


def assign(rows, ids, previous):
    """Reserve removed names and append new item and entity IDs in one space."""
    highest = -1
    for (group, key), (index, _) in previous.items():
        kind = group.removeprefix("retired_")
        if kind in ("item", "entity"):
            if key not in rows[kind]:
                kind = "retired_" + kind
                rows[kind][key] = {}
            ids[kind, key] = index
            highest = max(index, highest)
    for group in ("item", "entity"):
        for key in sorted(rows[group]):
            if (group, key) not in ids:
                highest += 1
                ids[group, key] = highest
    check(highest < 32767, "world ID space exhausted")


def encode(rows, ids, audit, target, build):
    """Serialize canonical rows for review and the offline Cargo build."""
    def compact(data):
        return json.dumps(data, sort_keys=True, separators=(",", ":"), allow_nan=False)

    lines = []
    counts = {}
    used = set()
    for group, entries in sorted(rows.items()):
        check(entries, f"empty group {group}")
        counts[group] = len(entries)
        for key, props in sorted(entries.items()):
            check(key.isprintable() and key == key.strip() and key, f"invalid {group} key {key!r}")
            index = ids.get((group, key), "")
            if index != "":
                namespace = "world" if group.removeprefix("retired_") in ("item", "entity") else group
                check((namespace, index) not in used and index >= 0, f"invalid index {group} {index}")
                used.add((namespace, index))
            lines.append(f"{group}\t{key}\t{index}\t{compact(props)}\n")
    data = "".join(lines)
    metadata = {"counts": counts, "audit": audit, "sha256": hashlib.sha256(data.encode()).hexdigest()}
    return f"build\t{target}\t{build}\t{compact(metadata)}\n" + data


def refresh(client, reference, previous):
    """Generate a candidate in memory before changing any repository file."""
    target, build = version(client, reference)
    media = client / "media"
    rows = defaultdict(dict)
    ids = {}
    audit = Counter()
    scripts(media, rows, audit)
    registries(reference, rows, ids)
    tiles(media, rows, ids, audit)
    map_audit(media, rows, audit)
    appearance(media, rows)
    animations(media, rows)
    links(rows, audit)
    classify_tiles(media, rows, audit)
    assign(rows, ids, previous)
    data = encode(rows, ids, audit, target, build)
    for group in sorted(set(rows) | {k for k, _ in previous}):
        before = {key for kind, key in previous if kind == group}
        after = rows[group].keys()
        changed = sum(previous[group, k] != (ids.get((group, k)), rows[group][k])
                      for k in before & after)
        if before != after or changed:
            print(f"{group}: {len(after)} (+{len(after - before)} -{len(before - after)} ~{changed})")
    print(f"Build {target}, {len(rows)} groups, {sum(map(len, rows.values()))} records")
    print(json.dumps(audit, sort_keys=True))
    return data


def publish(path, data):
    """Verify a candidate before publishing, retaining it if a write fails."""
    temp = path.with_suffix(".tsv.new")
    payload = data.encode()
    temp.write_bytes(payload)
    snapshot(temp)
    try:
        temp.replace(path)
    except PermissionError:
        # Some Windows file systems permit writing but deny replacing an existing file.
        print("Atomic replacement denied. Keeping the validated candidate until readback.")
        path.write_bytes(payload)
        check(path.read_bytes() == payload, f"write failed, recover from {temp}")
        temp.unlink()


def main():
    """Check repository data alone or compare and refresh from an explicit client."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--client", type=Path, help="stock ProjectZomboid client root")
    parser.add_argument("--reference", type=Path, default=ROOT / ".decompiled")
    parser.add_argument("--write", action="store_true", help="replace the reviewed catalog input")
    args = parser.parse_args()
    previous = snapshot(SNAPSHOT)
    if args.client is None:
        if args.write:
            parser.error("--write requires --client")
        print(f"Snapshot verified: {len(previous)} records.")
        return
    data = refresh(args.client.resolve(), args.reference, previous)
    if data == text(SNAPSHOT):
        print("Catalog matches the client.")
    elif args.write:
        publish(SNAPSHOT, data)
        print("Catalog refreshed. Review the diff before distribution.")
    else:
        raise SystemExit("Catalog differs. Review the counts and re-run with --write to update.")


if __name__ == "__main__":
    main()
