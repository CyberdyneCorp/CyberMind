//! Looks through an update before `yrs` does.
//!
//! Updates come from other people's computers. Ours use a small part of the
//! format, and everything else is refused here: other kinds of content, numbers
//! that promise more than the bytes hold, and clocks that would overflow.

use std::collections::HashSet;

use anyhow::{Context, Result, bail, ensure};

/// The only root type.
pub(crate) const ROOT: &str = "items";

/// Clocks are signed in some places of `yrs`.
const MAX_CLOCK: u64 = 1 << 31;
const MAX_CLIENT: u64 = 1 << 53;

const HAS_ORIGIN: u8 = 0x80;
const HAS_RIGHT_ORIGIN: u8 = 0x40;
const HAS_KEY: u8 = 0x20;

/// The changes of one client in an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    pub client: u64,
    pub start: u32,
    pub end: u32,
}

/// Returns which changes the update has.
pub(crate) fn inspect(update: &[u8]) -> Result<Vec<Run>> {
    let mut bytes = Bytes(update);
    let mut runs = Vec::new();
    let mut clients = HashSet::new();
    for _ in 0..bytes.number(u64::MAX)? {
        let blocks = bytes.number(u64::MAX)?;
        let client = bytes.number(MAX_CLIENT)?;
        ensure!(clients.insert(client), "a client is listed twice");
        let start = bytes.number(MAX_CLOCK)?;
        let mut end = start;
        for _ in 0..blocks {
            let length = bytes.block()?;
            ensure!(length > 0, "a change is empty");
            end += length;
            ensure!(end < MAX_CLOCK, "a client has too many changes");
        }
        runs.push(Run {
            client,
            start: u32::try_from(start)?,
            end: u32::try_from(end)?,
        });
    }
    bytes.deletions()?;
    ensure!(bytes.0.is_empty(), "there is something after the update");
    Ok(runs)
}

/// Looks through a state vector, which says what someone has.
pub(crate) fn inspect_version(version: &[u8]) -> Result<()> {
    let mut bytes = Bytes(version);
    for _ in 0..bytes.number(u64::MAX)? {
        bytes.number(MAX_CLIENT)?;
        bytes.number(MAX_CLOCK)?;
    }
    ensure!(bytes.0.is_empty(), "there is something after the version");
    Ok(())
}

/// What is left to read.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn byte(&mut self) -> Result<u8> {
        let (first, rest) = self.0.split_first().context("the update ends early")?;
        self.0 = rest;
        Ok(*first)
    }

    /// Seven bits in each byte, the lowest first.
    fn number(&mut self, max: u64) -> Result<u64> {
        let mut number = 0;
        for shift in (0..63).step_by(7) {
            let byte = self.byte()?;
            number |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                ensure!(number <= max, "a number is too large");
                return Ok(number);
            }
        }
        bail!("a number is too long")
    }

    fn text(&mut self) -> Result<&'a str> {
        let length = usize::try_from(self.number(u64::MAX)?)?;
        let (text, rest) = self
            .0
            .split_at_checked(length)
            .context("the update ends early")?;
        self.0 = rest;
        Ok(std::str::from_utf8(text)?)
    }

    fn id(&mut self) -> Result<()> {
        self.number(MAX_CLIENT)?;
        self.number(MAX_CLOCK)?;
        Ok(())
    }

    /// Returns the length of the block.
    fn block(&mut self) -> Result<u64> {
        let info = self.byte()?;
        // Changes that nobody needs any more.
        if info == 0 {
            return self.number(MAX_CLOCK);
        }
        let origins = [HAS_ORIGIN, HAS_RIGHT_ORIGIN];
        let origins = origins.iter().filter(|flag| info & **flag != 0).count();
        for _ in 0..origins {
            self.id()?;
        }
        if origins == 0 {
            match self.number(1)? {
                1 => ensure!(self.text()? == ROOT, "a root is unknown"),
                _ => self.id()?,
            }
            if info & HAS_KEY != 0 {
                self.text()?;
            }
        }
        self.content(info & 0x0f)
    }

    fn content(&mut self, kind: u8) -> Result<u64> {
        match kind {
            // Something that was deleted.
            1 => self.number(MAX_CLOCK),
            // Characters of a note, counted as in JavaScript.
            4 => Ok(self.text()?.encode_utf16().count() as u64),
            // A note.
            7 => {
                ensure!(self.byte()? == 2, "a type is unknown");
                Ok(1)
            }
            // Values of fields.
            8 => {
                let count = self.number(MAX_CLOCK)?;
                for _ in 0..count {
                    ensure!(self.byte()? == 119, "a value is not a text");
                    self.text()?;
                }
                Ok(count)
            }
            _ => bail!("a kind of change is unknown"),
        }
    }

    fn deletions(&mut self) -> Result<()> {
        let mut clients = HashSet::new();
        for _ in 0..self.number(u64::MAX)? {
            let client = self.number(MAX_CLIENT)?;
            ensure!(clients.insert(client), "a client is listed twice");
            for _ in 0..self.number(u64::MAX)? {
                let (start, length) = (self.number(MAX_CLOCK)?, self.number(MAX_CLOCK)?);
                ensure!(start + length < MAX_CLOCK, "a deletion is too long");
            }
        }
        Ok(())
    }
}
