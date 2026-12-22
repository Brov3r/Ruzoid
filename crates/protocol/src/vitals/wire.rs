//! Bounded big-endian primitives used by player state packets.
use super::Error;

/// Local bound for a single trait or perk collection.
const LIMIT: usize = 64;

/// Returns whether `text` is a short, printable field name.
fn valid(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 128 && !text.chars().any(char::is_control)
}

/// Unconsumed bytes borrowed from one input envelope.
pub(super) struct Reader<'a>(
    /// The remaining suffix for the lifetime of the input.
    pub(super) &'a [u8],
);

/// Field readers advance the cursor. Discard it on any error.
impl Reader<'_> {
    /// Consumes the next `N` bytes in wire order.
    ///
    /// # Errors
    ///
    /// Rejects a short field without consuming it.
    pub(super) fn take<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        crate::login::take(&mut self.0).map_err(|_| Error::Length)
    }

    /// Consumes one signed 32-bit value.
    ///
    /// # Errors
    ///
    /// Rejects a short integer.
    pub(super) fn int(&mut self) -> Result<i32, Error> {
        Ok(i32::from_be_bytes(self.take()?))
    }

    /// Consumes one finite single-precision value.
    ///
    /// # Errors
    ///
    /// Rejects a truncated field, infinity or NaN.
    pub(super) fn float(&mut self) -> Result<f32, Error> {
        let value = f32::from_be_bytes(self.take()?);
        if !value.is_finite() {
            return Err(Error::Field);
        }
        Ok(value)
    }

    /// Reads `N` consecutive finite floats into a fixed-size array.
    ///
    /// # Errors
    ///
    /// Rejects a truncated or nonfinite entry.
    pub(super) fn floats<const N: usize>(&mut self) -> Result<[f32; N], Error> {
        let mut values = [0.0; N];
        for value in &mut values {
            *value = self.float()?;
        }
        Ok(values)
    }

    /// Consumes one Boolean byte.
    ///
    /// # Errors
    ///
    /// Rejects a missing byte or a value above one.
    pub(super) fn flag(&mut self) -> Result<bool, Error> {
        match self.take()? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(Error::Field),
        }
    }

    /// Reads a bounded field name from a signed length and UTF-8 bytes.
    ///
    /// # Errors
    ///
    /// Rejects lengths outside 1–128 bytes, truncation and invalid text.
    pub(super) fn name(&mut self) -> Result<String, Error> {
        let len = usize::try_from(i16::from_be_bytes(self.take()?)).map_err(|_| Error::Length)?;
        if !(1..=128).contains(&len) {
            return Err(Error::Length);
        }
        let (bytes, rest) = self.0.split_at_checked(len).ok_or(Error::Length)?;
        let text = str::from_utf8(bytes).map_err(|_| Error::Field)?;
        if !valid(text) {
            return Err(Error::Field);
        }
        self.0 = rest;
        Ok(text.to_owned())
    }

    /// Reads a collection of named values using `value` to consume each `T`.
    ///
    /// Returns entries in wire order after validating the count and names.
    ///
    /// # Errors
    ///
    /// Rejects excessive or negative counts, incomplete or malformed values
    /// and duplicate keys.
    pub(super) fn entries<T>(
        &mut self,
        mut value: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<(String, T)>, Error> {
        let n = usize::try_from(self.int()?).map_err(|_| Error::Length)?;
        if n > LIMIT || n > self.0.len() / 3 {
            return Err(Error::Length);
        }
        let mut result = Vec::with_capacity(n);
        for _ in 0..n {
            let key = self.name()?;
            if result.iter().any(|(name, _)| name == &key) {
                return Err(Error::Field);
            }
            result.push((key, value(self)?));
        }
        Ok(result)
    }
}

/// A single output envelope under construction.
pub(super) struct Writer(
    /// Bytes in emission order.
    pub(super) Vec<u8>,
);

/// Wire field emitters. Discard a partial writer after any failure.
impl Writer {
    /// Appends signed `value` in big-endian order.
    pub(super) fn int(&mut self, value: i32) {
        self.0.extend(value.to_be_bytes())
    }
    /// Appends Boolean `value` as one byte.
    pub(super) fn flag(&mut self, value: bool) {
        self.0.push(u8::from(value))
    }
    /// Appends a single-precision `value`.
    ///
    /// # Errors
    ///
    /// Rejects infinities and NaNs before writing.
    pub(super) fn float(&mut self, value: f32) -> Result<(), Error> {
        if !value.is_finite() {
            return Err(Error::Field);
        }
        self.0.extend(value.to_be_bytes());
        Ok(())
    }
    /// Writes each of the supplied `values` in order.
    ///
    /// # Errors
    ///
    /// Rejects a nonfinite entry.
    pub(super) fn floats(&mut self, values: &[f32]) -> Result<(), Error> {
        for value in values {
            self.float(*value)?;
        }
        Ok(())
    }
    /// Writes a bounded identifier `text` with its UTF-8 byte length.
    ///
    /// # Errors
    ///
    /// Rejects blank strings, control characters and names over 128 bytes.
    pub(super) fn name(&mut self, text: &str) -> Result<(), Error> {
        if !valid(text) {
            return Err(Error::Field);
        }
        self.0.extend(
            i16::try_from(text.len())
                .map_err(|_| Error::Length)?
                .to_be_bytes(),
        );
        self.0.extend(text.as_bytes());
        Ok(())
    }
    /// Writes each pair in `entries` in order, passing its `T` to `write`.
    ///
    /// # Errors
    ///
    /// Rejects more than 64 entries, duplicate or invalid keys and
    /// unrepresentable values.
    pub(super) fn entries<T>(
        &mut self,
        entries: &[(String, T)],
        mut write: impl FnMut(&mut Self, &T) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if entries.len() > LIMIT {
            return Err(Error::Length);
        }
        self.int(i32::try_from(entries.len()).map_err(|_| Error::Length)?);
        let mut seen = std::collections::HashSet::new();
        for (key, value) in entries {
            self.name(key)?;
            if !seen.insert(key) {
                return Err(Error::Field);
            }
            write(self, value)?;
        }
        Ok(())
    }
}
