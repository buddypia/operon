use crate::prelude::*;
use crate::{
    ItemIcon, ProjectAppearanceStore, CUSTOM_ICONS_DIRECTORY, CUSTOM_ICON_MAX_DIMENSION,
    CUSTOM_ICON_NORMALIZED_SIZE, CUSTOM_ICON_UPLOAD_MAX_BYTES, PROJECT_APPEARANCE_FILE_MAX_BYTES,
    PROJECT_APPEARANCE_FILE_NAME,
};
use std::hash::{Hash, Hasher};

#[inline]
pub(crate) const fn mix_unordered_u64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[derive(Clone, Copy)]
pub(crate) struct FastHasher {
    state: u64,
}

impl FastHasher {
    const SEED: u64 = 0x517c_c1b7_2722_0a95;
    const PRIME: u64 = 0x9e37_79b9_7f4a_7c15;

    #[inline]
    pub(crate) const fn new() -> Self {
        Self { state: Self::SEED }
    }

    #[inline]
    fn combine(&mut self, word: u64) {
        self.state = (self.state.rotate_left(5) ^ word).wrapping_mul(Self::PRIME);
    }
}

impl Default for FastHasher {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        mix_unordered_u64(self.state)
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (chunks, mut rest) = bytes.as_chunks::<8>();
        for &chunk in chunks {
            self.combine(u64::from_le_bytes(chunk));
        }
        if rest.len() >= 4 {
            let (head, tail) = rest.split_at(4);
            let word = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as u64;
            self.combine(word);
            rest = tail;
        }
        if rest.len() >= 2 {
            let (head, tail) = rest.split_at(2);
            let word = u16::from_le_bytes([head[0], head[1]]) as u64;
            self.combine(word);
            rest = tail;
        }
        if let Some(&last) = rest.first() {
            self.combine(last as u64);
        }
        self.combine(bytes.len() as u64);
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.combine(i as u64);
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.combine(i as u64);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.combine(i as u64);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.combine(i);
    }

    #[inline]
    fn write_u128(&mut self, i: u128) {
        self.combine(i as u64);
        self.combine((i >> 64) as u64);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.combine(i as u64);
    }

    #[inline]
    fn write_i8(&mut self, i: i8) {
        self.combine(i as u8 as u64);
    }

    #[inline]
    fn write_i16(&mut self, i: i16) {
        self.combine(i as u16 as u64);
    }

    #[inline]
    fn write_i32(&mut self, i: i32) {
        self.combine(i as u32 as u64);
    }

    #[inline]
    fn write_i64(&mut self, i: i64) {
        self.combine(i as u64);
    }

    #[inline]
    fn write_i128(&mut self, i: i128) {
        self.write_u128(i as u128);
    }

    #[inline]
    fn write_isize(&mut self, i: isize) {
        self.combine(i as usize as u64);
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct UnorderedHash {
    sum: u64,
    xor: u64,
    count: u64,
}

impl UnorderedHash {
    #[inline]
    pub(crate) fn insert_hash(&mut self, entry_hash: u64) {
        let mixed = mix_unordered_u64(entry_hash);
        self.sum = self.sum.wrapping_add(mixed);
        self.xor ^= mixed;
        self.count = self.count.wrapping_add(1);
    }

    #[inline]
    pub(crate) fn insert<T: Hash>(&mut self, value: &T) {
        let mut h = FastHasher::new();
        value.hash(&mut h);
        self.insert_hash(h.finish());
    }

    #[inline]
    pub(crate) fn finish(self, into: &mut FastHasher) {
        self.sum.hash(into);
        self.xor.hash(into);
        self.count.hash(into);
    }
}

/// A `HashMap` paired with a monotonic mutation counter so frame-level caches
/// can fingerprint large snapshots (such as 12k-file project scans) in O(1)
/// without missing `insert`, `remove`, `clear`, or in-place `get_mut` edits.
#[derive(Debug, Clone)]
pub(crate) struct VersionedMap<K, V> {
    inner: HashMap<K, V>,
    generation: u64,
}

impl<K, V> Default for VersionedMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> VersionedMap<K, V> {
    pub(crate) fn new() -> Self {
        Self {
            inner: HashMap::new(),
            generation: 0,
        }
    }

    #[inline]
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    #[inline]
    fn bump(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    #[inline]
    pub(crate) fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: std::borrow::Borrow<Q> + Eq + Hash,
        Q: ?Sized + Eq + Hash,
    {
        self.inner.get(key)
    }

    #[cfg(test)]
    #[inline]
    pub(crate) fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: std::borrow::Borrow<Q> + Eq + Hash,
        Q: ?Sized + Eq + Hash,
    {
        let value = self.inner.get_mut(key)?;
        self.generation = self.generation.wrapping_add(1);
        Some(value)
    }

    #[inline]
    pub(crate) fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: std::borrow::Borrow<Q> + Eq + Hash,
        Q: ?Sized + Eq + Hash,
    {
        self.inner.contains_key(key)
    }

    #[inline]
    pub(crate) fn insert(&mut self, key: K, value: V) -> Option<V>
    where
        K: Eq + Hash,
    {
        self.bump();
        self.inner.insert(key, value)
    }

    #[inline]
    pub(crate) fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: std::borrow::Borrow<Q> + Eq + Hash,
        Q: ?Sized + Eq + Hash,
    {
        let removed = self.inner.remove(key);
        if removed.is_some() {
            self.bump();
        }
        removed
    }
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
/// How long to leave between two readings of every session (change 275).
pub(crate) fn session_poll_interval(focused: bool) -> Duration {
    if focused {
        crate::SESSION_POLL_INTERVAL
    } else {
        crate::SESSION_POLL_INTERVAL_UNFOCUSED
    }
}

/// SHA-256 as FIPS 180-4 describes it. Written out rather than taken from a
/// crate because the one caller — the trust hash Codex expects beside a hook
/// entry — is not worth a dependency, and a dependency is a paused surface.
pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    const ROUND_CONSTANTS: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = bytes.to_vec();
    let bit_length = (bytes.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut schedule = [0u32; 64];
        for (index, word) in block.as_chunks::<4>().0.iter().enumerate() {
            schedule[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for index in 16..64 {
            let near = schedule[index - 15];
            let far = schedule[index - 2];
            let sigma0 = near.rotate_right(7) ^ near.rotate_right(18) ^ (near >> 3);
            let sigma1 = far.rotate_right(17) ^ far.rotate_right(19) ^ (far >> 10);
            schedule[index] = schedule[index - 16]
                .wrapping_add(sigma0)
                .wrapping_add(schedule[index - 7])
                .wrapping_add(sigma1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (round, constant) in ROUND_CONSTANTS.iter().enumerate() {
            let big_sigma1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(big_sigma1)
                .wrapping_add(choice)
                .wrapping_add(*constant)
                .wrapping_add(schedule[round]);
            let big_sigma0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = big_sigma0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut digest = [0u8; 32];
    for (index, word) in state.iter().enumerate() {
        digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    sha256(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The text a terminal would show, with the control sequences taken out.
///
/// `tmux capture-pane -e` keeps the escapes, which is what the terminal pane in
/// `src/ui/terminal.rs` wants and what any *reader* of a capture has to undo
/// first. Claude Code paints a selected menu line one word at a time, so
/// `No, exit` reaches a caller as `ESC[38;5;153mNo,ESC[39m ESC[38;5;153mexit`
/// and matching it as a substring finds nothing.
///
/// Two families, because a real capture carries both:
///
/// - **CSI** — `ESC [`, parameters, then one byte in `0x40..=0x7e`. Colour is
///   the common case, but cursor moves and erases come through the same door.
/// - **OSC** — `ESC ]`, a string, then `BEL` or `ESC \`. Claude Code wraps its
///   "Security guide" link in one, and a stripper written only for colour
///   leaves `]8;id=…;https://…` sitting in the middle of the text.
///
/// Anything else after `ESC` drops the `ESC` alone and keeps the byte after it.
/// That is deliberately the timid choice: an unrecognised sequence leaks one or
/// two characters into the text, where guessing at its length would eat words
/// that were on screen. Leaking is visible in a failing match; eating is not.
///
/// A sequence cut off by the end of the input is dropped rather than emitted —
/// a capture taken while a CLI is mid-write can halve one, and half an escape
/// is not text either.
pub(crate) fn strip_terminal_escapes(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut plain = String::with_capacity(text.len());
    let mut copied = 0;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != 0x1b {
            index += 1;
            continue;
        }
        let end = match bytes.get(index + 1) {
            Some(b'[') => bytes[index + 2..]
                .iter()
                .position(|byte| (0x40..=0x7e).contains(byte))
                .map(|offset| index + 2 + offset + 1),
            Some(b']') => operating_system_command_end(bytes, index + 2),
            Some(b'\\') => Some(index + 2),
            // The three-byte escapes: `ESC <intermediate> <final>`. Charset
            // designation (`ESC ( B`, the ASCII reset a TUI emits after drawing
            // a box in the line-drawing set), `ESC % G` for UTF-8, `ESC # 8`,
            // and `ESC SP F`. Stripped as two bytes instead of three they leave
            // `(B`, `%G` or `#8` behind — and the position they leave it in is
            // the head of the line, which is the one place a stray pair costs a
            // cursor match and takes automatic approval down with it.
            //
            // The `is_ascii` test is what keeps every `end` in this match on a
            // character boundary, which is what keeps the slices below from
            // panicking. The other branches get that for free: a CSI final
            // byte, `BEL`, and `\` are all ASCII by definition, and this is the
            // one place the byte being stepped over is not.
            Some(b'(' | b')' | b'*' | b'+' | b'#' | b'%' | b' ')
                if bytes.get(index + 2).is_some_and(u8::is_ascii) =>
            {
                Some(index + 3)
            }
            Some(_) => Some(index + 1),
            None => None,
        };
        plain.push_str(&text[copied..index]);
        let Some(end) = end else {
            // Unterminated: there is no text after it to keep.
            return plain;
        };
        index = end;
        copied = end;
    }
    plain.push_str(&text[copied..]);
    plain
}

/// Where the OSC string opened at `start` ends, past its terminator.
///
/// `BEL` and `ESC \` both close one. xterm has accepted either for decades and
/// the agent CLIs use both, so a reader that knows only the standard one stops
/// at the wrong byte on half the terminals it meets.
pub(crate) fn operating_system_command_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut index = start;
    while index < bytes.len() {
        match bytes[index] {
            0x07 => return Some(index + 1),
            0x1b if bytes.get(index + 1) == Some(&b'\\') => return Some(index + 2),
            _ => index += 1,
        }
    }
    None
}

pub(crate) fn relative_time(timestamp: u64) -> String {
    let seconds = now().saturating_sub(timestamp);
    match seconds {
        0..=59 => tr("たった今").into(),
        60..=3599 => tf!("{p0} 分前", p0 = seconds / 60),
        3600..=86399 => tf!("{p0} 時間前", p0 = seconds / 3600),
        _ => tf!("{p0} 日前", p0 = seconds / 86400),
    }
}

/// How long until a moment in the future, said the way a person would.
///
/// `time_until_detailed_from` cut to fit a toolbar chip: `15 分`, `2 時間`, `3 日`.
#[cfg(test)]
pub(crate) fn time_until_compact(timestamp: u64) -> String {
    time_until_compact_from(timestamp, now())
}

pub(crate) fn time_until_compact_from(timestamp: u64, current: u64) -> String {
    let seconds = timestamp.saturating_sub(current);
    match seconds {
        0 => tr("まもなく").into(),
        1..=3599 => tf!("{p0} 分", p0 = seconds.div_ceil(60)),
        3600..=86399 => tf!("{p0} 時間", p0 = seconds / 3600),
        _ => tf!("{p0} 日", p0 = seconds / 86400),
    }
}

/// Howard Hinnant's civil-from-days conversion: Unix day number to `(year, month, day)`.
pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

/// Day of week for Unix day number: `0 = Sun .. 6 = Sat`.
pub(crate) fn weekday_from_days(days: i64) -> u8 {
    (days + 4).rem_euclid(7) as u8
}

/// Maximum bytes read from `/etc/localtime` when loading the local timezone.
const LOCAL_TZ_MAX_BYTES: u64 = 256 * 1024;

/// Parsed RFC 8536 TZif transition table for pure-safe local clock formatting
/// without external date crates or `unsafe` `localtime_r`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalTz {
    transitions: Vec<(i64, i32)>,
    default_offset: i32,
}

impl LocalTz {
    pub(crate) fn offset_at(&self, unix_secs: i64) -> i32 {
        let idx = self.transitions.partition_point(|&(ts, _)| ts <= unix_secs);
        if idx == 0 {
            self.default_offset
        } else {
            self.transitions[idx - 1].1
        }
    }
}

fn read_be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_be_i32(bytes: &[u8], offset: usize) -> Option<i32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_be_i64(bytes: &[u8], offset: usize) -> Option<i64> {
    let slice = bytes.get(offset..offset.checked_add(8)?)?;
    Some(i64::from_be_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn tzif_counts(bytes: &[u8], start: usize) -> Option<(u8, [usize; 6])> {
    let header = bytes.get(start..start.checked_add(44)?)?;
    if &header[..4] != b"TZif" {
        return None;
    }
    let version = header[4];
    let counts = [
        read_be_u32(header, 20)? as usize, // isutcnt
        read_be_u32(header, 24)? as usize, // isstdcnt
        read_be_u32(header, 28)? as usize, // leapcnt
        read_be_u32(header, 32)? as usize, // timecnt
        read_be_u32(header, 36)? as usize, // typecnt
        read_be_u32(header, 40)? as usize, // charcnt
    ];
    Some((version, counts))
}

/// Parse an RFC 8536 TZif file (v1 32-bit or v2/v3/v4 64-bit payload).
pub(crate) fn parse_tzif(bytes: &[u8]) -> Option<LocalTz> {
    let (v1_ver, [isut1, isstd1, leap1, time1, type1, char1]) = tzif_counts(bytes, 0)?;
    let (data_start, time_size, timecnt, typecnt) = match v1_ver {
        b'2' | b'3' | b'4' => {
            let v1_body = time1
                .checked_mul(4)?
                .checked_add(time1)?
                .checked_add(type1.checked_mul(6)?)?
                .checked_add(char1)?
                .checked_add(leap1.checked_mul(8)?)?
                .checked_add(isstd1)?
                .checked_add(isut1)?;
            let v2_header = 44usize.checked_add(v1_body)?;
            let (_, [_, _, _, time2, type2, _]) = tzif_counts(bytes, v2_header)?;
            (v2_header.checked_add(44)?, 8usize, time2, type2)
        }
        0 => (44usize, 4usize, time1, type1),
        _ => return None,
    };
    if typecnt == 0 {
        return None;
    }
    let times_len = timecnt.checked_mul(time_size)?;
    let types_start = data_start.checked_add(times_len)?;
    let ttinfo_start = types_start.checked_add(timecnt)?;
    let ttinfo_len = typecnt.checked_mul(6)?;
    let ttinfo_end = ttinfo_start.checked_add(ttinfo_len)?;
    if ttinfo_end > bytes.len() {
        return None;
    }
    let mut offsets = Vec::with_capacity(typecnt);
    for idx in 0..typecnt {
        offsets.push(read_be_i32(bytes, ttinfo_start + idx * 6)?);
    }
    let mut transitions = Vec::with_capacity(timecnt);
    for idx in 0..timecnt {
        let ts = if time_size == 8 {
            read_be_i64(bytes, data_start + idx * 8)?
        } else {
            i64::from(read_be_i32(bytes, data_start + idx * 4)?)
        };
        let type_idx = *bytes.get(types_start + idx)? as usize;
        let offset = *offsets.get(type_idx)?;
        transitions.push((ts, offset));
    }
    transitions.sort_by_key(|&(ts, _)| ts);
    Some(LocalTz {
        default_offset: offsets[0],
        transitions,
    })
}

static LOCAL_TZ: std::sync::OnceLock<Option<LocalTz>> = std::sync::OnceLock::new();

fn read_local_tz_file(path: &Path) -> Option<LocalTz> {
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(LOCAL_TZ_MAX_BYTES).read_to_end(&mut bytes).ok()?;
    parse_tzif(&bytes)
}

/// Load `/etc/localtime` into memory once. Call from background workers so
/// drawing frames never touch the filesystem.
pub(crate) fn warm_local_timezone() {
    let _ = LOCAL_TZ.get_or_init(|| read_local_tz_file(Path::new("/etc/localtime")));
}

/// Cached local UTC offset (seconds east of UTC) at `unix_secs`, or `None`
/// if `warm_local_timezone` has not run yet or `/etc/localtime` could not be parsed.
pub(crate) fn local_tz_offset_at(unix_secs: u64) -> Option<i32> {
    let tz = LOCAL_TZ.get()?.as_ref()?;
    Some(tz.offset_at(i64::try_from(unix_secs).ok()?))
}

fn local_datetime(unix_secs: u64, offset_secs: i32) -> (i64, u32, u32, u8, u32, u32) {
    let local = (unix_secs as i64).saturating_add(i64::from(offset_secs));
    let days = local.div_euclid(86_400);
    let secs_of_day = local.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let weekday = weekday_from_days(days);
    let hour = (secs_of_day / 3_600) as u32;
    let minute = ((secs_of_day % 3_600) / 60) as u32;
    (year, month, day, weekday, hour, minute)
}

fn weekday_clock_compact(weekday: u8, time: &str) -> String {
    match weekday {
        0 => tf!("日 {time}", time = time),
        1 => tf!("月 {time}", time = time),
        2 => tf!("火 {time}", time = time),
        3 => tf!("水 {time}", time = time),
        4 => tf!("木 {time}", time = time),
        5 => tf!("金 {time}", time = time),
        _ => tf!("土 {time}", time = time),
    }
}

fn weekday_clock_detailed(weekday: u8, month: u32, day: u32, time: &str) -> String {
    match weekday {
        0 => tf!("{m}/{d}（日）{time}", m = month, d = day, time = time),
        1 => tf!("{m}/{d}（月）{time}", m = month, d = day, time = time),
        2 => tf!("{m}/{d}（火）{time}", m = month, d = day, time = time),
        3 => tf!("{m}/{d}（水）{time}", m = month, d = day, time = time),
        4 => tf!("{m}/{d}（木）{time}", m = month, d = day, time = time),
        5 => tf!("{m}/{d}（金）{time}", m = month, d = day, time = time),
        _ => tf!("{m}/{d}（土）{time}", m = month, d = day, time = time),
    }
}

/// Compact local reset time for a toolbar chip: `18:00` today, `金 14:00` /
/// `Fri 14:00` / `금 14:00` within 7 days, or `1/4 14:00` further out.
#[cfg(test)]
pub(crate) fn format_reset_clock_compact(resets_at: u64, current: u64, offset_secs: i32) -> String {
    format_reset_clock_compact_offsets(resets_at, current, offset_secs, offset_secs)
}

fn format_reset_clock_compact_offsets(
    resets_at: u64,
    current: u64,
    current_offset_secs: i32,
    reset_offset_secs: i32,
) -> String {
    let (cy, cm, cd, _, _, _) = local_datetime(current, current_offset_secs);
    let (ry, rm, rd, rw, rh, rmin) = local_datetime(resets_at, reset_offset_secs);
    let time = format!("{rh:02}:{rmin:02}");
    if (cy, cm, cd) == (ry, rm, rd) && resets_at.saturating_sub(current) < 86_400 {
        time
    } else if resets_at.saturating_sub(current) < 7 * 86_400 {
        weekday_clock_compact(rw, &time)
    } else {
        format!("{rm}/{rd} {time}")
    }
}

/// Detailed local reset date/clock for popovers and tooltips: `18:00` today,
/// otherwise `1/2（金）14:00` / `1/2 Fri 14:00` / `1/2(금) 14:00`.
#[cfg(test)]
pub(crate) fn format_reset_clock_detailed(
    resets_at: u64,
    current: u64,
    offset_secs: i32,
) -> String {
    format_reset_clock_detailed_offsets(resets_at, current, offset_secs, offset_secs)
}

fn format_reset_clock_detailed_offsets(
    resets_at: u64,
    current: u64,
    current_offset_secs: i32,
    reset_offset_secs: i32,
) -> String {
    let (cy, cm, cd, _, _, _) = local_datetime(current, current_offset_secs);
    let (ry, rm, rd, rw, rh, rmin) = local_datetime(resets_at, reset_offset_secs);
    let time = format!("{rh:02}:{rmin:02}");
    if (cy, cm, cd) == (ry, rm, rd) && resets_at.saturating_sub(current) < 86_400 {
        time
    } else {
        weekday_clock_detailed(rw, rm, rd, &time)
    }
}

/// Compact local 5-hour reset clock for a toolbar chip: `02:33` when within
/// 24 hours (including across midnight), otherwise `format_reset_clock_compact`.
#[cfg(test)]
pub(crate) fn format_five_hour_reset_clock(
    resets_at: u64,
    current: u64,
    offset_secs: i32,
) -> String {
    format_five_hour_reset_clock_offsets(resets_at, current, offset_secs, offset_secs)
}

fn format_five_hour_reset_clock_offsets(
    resets_at: u64,
    current: u64,
    current_offset_secs: i32,
    reset_offset_secs: i32,
) -> String {
    if resets_at.saturating_sub(current) < 86_400 {
        let (_, _, _, _, rh, rmin) = local_datetime(resets_at, reset_offset_secs);
        format!("{rh:02}:{rmin:02}")
    } else {
        format_reset_clock_compact_offsets(
            resets_at,
            current,
            current_offset_secs,
            reset_offset_secs,
        )
    }
}

/// Compact 5-hour reset label for a toolbar chip using the cached local
/// timezone when available, falling back to relative duration.
pub(crate) fn format_five_hour_reset_chip(resets_at: u64, current: u64) -> String {
    match local_tz_offset_at(resets_at) {
        Some(reset_offset) => {
            let current_offset = local_tz_offset_at(current).unwrap_or(reset_offset);
            format_five_hour_reset_clock_offsets(resets_at, current, current_offset, reset_offset)
        }
        None => time_until_compact_from(resets_at, current),
    }
}

/// Compact weekly reset label for a toolbar chip using the cached local
/// timezone when available, falling back to relative duration.
pub(crate) fn format_weekly_reset_chip(resets_at: u64, current: u64) -> String {
    match local_tz_offset_at(resets_at) {
        Some(reset_offset) => {
            let current_offset = local_tz_offset_at(current).unwrap_or(reset_offset);
            format_reset_clock_compact_offsets(resets_at, current, current_offset, reset_offset)
        }
        None => time_until_compact_from(resets_at, current),
    }
}

/// Detailed reset label combining local weekday/clock and countdown for
/// popovers and tooltips when the local timezone cache is warm.
pub(crate) fn format_reset_with_clock(resets_at: u64, current: u64) -> String {
    let countdown = time_until_detailed_from(resets_at, current);
    match local_tz_offset_at(resets_at) {
        Some(reset_offset) => {
            let current_offset = local_tz_offset_at(current).unwrap_or(reset_offset);
            format!(
                "{} · {}",
                format_reset_clock_detailed_offsets(
                    resets_at,
                    current,
                    current_offset,
                    reset_offset,
                ),
                countdown
            )
        }
        None => tf!("{p0}でリセット", p0 = countdown),
    }
}

/// Relative rather than a wall clock on purpose. A wall clock needs the local
/// offset, and this crate has neither a date library — a dependency is a paused
/// surface — nor a reason to reach `localtime_r` through `unsafe`. "In two
/// hours" is also the answer to the question actually being asked, which is
/// whether to keep working or to stop. Includes seconds under a minute, minutes
/// under a day, and hours under a week for the usage popover and tooltips.
pub(crate) fn time_until_detailed_from(timestamp: u64, current: u64) -> String {
    let seconds = timestamp.saturating_sub(current);
    match seconds {
        0 => tr("まもなく").into(),
        1..=59 => tf!("あと {p0} 秒", p0 = seconds),
        60..=3599 => tf!("あと {p0} 分", p0 = seconds.div_ceil(60)),
        3600..=86399 => {
            let hours = seconds / 3600;
            let mins = (seconds % 3600) / 60;
            if mins > 0 {
                tf!("あと {p0} 時間 {p1} 分", p0 = hours, p1 = mins)
            } else {
                tf!("あと {p0} 時間", p0 = hours)
            }
        }
        _ => {
            let days = seconds / 86400;
            let hours = (seconds % 86400) / 3600;
            if hours > 0 {
                tf!("あと {p0} 日 {p1} 時間", p0 = days, p1 = hours)
            } else {
                tf!("あと {p0} 日", p0 = days)
            }
        }
    }
}

/// Parse an ISO-8601 timestamp (`YYYY-MM-DDTHH:MM:SS[.frac](Z|±HH:MM|±HHMM)`)
/// into Unix epoch seconds without external date crates or `unsafe`.
pub(crate) fn parse_iso8601_epoch(text: &str) -> Option<u64> {
    let s = text.trim();
    let bytes = s.as_bytes();
    if bytes.len() < 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    if bytes[10] != b'T' && bytes[10] != b't' && bytes[10] != b' ' {
        return None;
    }
    let digits = |start: usize, len: usize| -> Option<i64> {
        let slice = bytes.get(start..start + len)?;
        if !slice.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let mut val = 0i64;
        for &b in slice {
            val = val * 10 + i64::from(b - b'0');
        }
        Some(val)
    };
    let year = digits(0, 4)?;
    let month = digits(5, 2)?;
    let day = digits(8, 2)?;
    let hour = digits(11, 2)?;
    let minute = digits(14, 2)?;
    let second = digits(17, 2)?;
    if !(1..=12).contains(&month)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=max_day).contains(&day) {
        return None;
    }
    let mut rest = bytes.get(19..)?;
    if rest.first() == Some(&b'.') {
        rest = &rest[1..];
        let frac_len = rest.iter().take_while(|b| b.is_ascii_digit()).count();
        if frac_len == 0 {
            return None;
        }
        rest = &rest[frac_len..];
    }
    let offset_secs: i64 = match rest {
        [b'Z'] | [b'z'] => 0,
        [sign @ (b'+' | b'-'), h1, h2, b':', m1, m2] | [sign @ (b'+' | b'-'), h1, h2, m1, m2]
            if h1.is_ascii_digit()
                && h2.is_ascii_digit()
                && m1.is_ascii_digit()
                && m2.is_ascii_digit() =>
        {
            let oh = i64::from(h1 - b'0') * 10 + i64::from(h2 - b'0');
            let om = i64::from(m1 - b'0') * 10 + i64::from(m2 - b'0');
            if oh > 23 || om > 59 {
                return None;
            }
            let mag = oh * 3600 + om * 60;
            if *sign == b'+' {
                mag
            } else {
                -mag
            }
        }
        _ => return None,
    };
    let days = days_from_civil(year, month, day);
    let secs = days
        .checked_mul(86_400)?
        .checked_add(hour * 3600 + minute * 60 + second)?
        .checked_sub(offset_secs)?;
    u64::try_from(secs).ok()
}

/// Howard Hinnant's civil-from-days inverse: days since 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Parse a reset timestamp from JSON: accepts positive epoch seconds (number or
/// numeric string) or ISO-8601 strings. Zero is treated as absent (`None`).
pub(crate) fn parse_reset_timestamp(value: &serde_json::Value) -> Option<u64> {
    if let Some(secs) = value.as_u64() {
        return (secs > 0).then_some(secs);
    }
    if let Some(secs) = value.as_f64() {
        if secs.is_finite() && secs >= 1.0 && secs < u64::MAX as f64 {
            return Some(secs as u64);
        }
        return None;
    }
    let text = value.as_str()?.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(secs) = text.parse::<u64>() {
        return (secs > 0).then_some(secs);
    }
    parse_iso8601_epoch(text)
}

pub(crate) fn open_in_external_editor(
    path: &Path,
    editor: crate::models::ExternalEditor,
) -> Result<()> {
    let _ = crate::models::ExternalEditor::ALL;
    if !path.exists() {
        anyhow::bail!(tf!("{path} が見つかりません", path = path.display()));
    }

    let mut command = Command::new(editor.command());
    command.arg(path);
    let direct_result = crate::exec::run_command_with_timeout(&mut command, Duration::from_secs(5));
    if let Ok(output) = direct_result {
        if output.status.success() {
            return Ok(());
        }
    }

    let app_name = match editor {
        crate::models::ExternalEditor::VsCode => Some("Visual Studio Code"),
        crate::models::ExternalEditor::Cursor => Some("Cursor"),
        crate::models::ExternalEditor::Zed => Some("Zed"),
        crate::models::ExternalEditor::Finder => None,
    };

    if let Some(app) = app_name {
        let mut fallback = Command::new("open");
        fallback.args(["-a", app]).arg(path);
        let fb_output =
            crate::exec::run_command_with_timeout(&mut fallback, Duration::from_secs(5))
                .map_err(|e| anyhow!("{}: {e}", editor.label()))?;
        if fb_output.status.success() {
            return Ok(());
        }
    }

    anyhow::bail!(tf!(
        "{editor} を起動できませんでした",
        editor = editor.label()
    ));
}

pub(crate) const MAX_CODE_CONTEXT_SNIPPET_BYTES: usize = 8_192;
pub(crate) const MAX_TERMINAL_ERROR_BYTES: usize = 4_096;
pub(crate) const MAX_TERMINAL_ERROR_SCAN_LINES: usize = 80;

/// Extended catalog of external IDEs, including AI-native and OSS editors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExternalIde {
    VsCode,
    Cursor,
    Zed,
    Windsurf,
    Antigravity,
    Void,
    Finder,
}

impl ExternalIde {
    pub(crate) const ALL: [Self; 7] = [
        Self::VsCode,
        Self::Cursor,
        Self::Zed,
        Self::Windsurf,
        Self::Antigravity,
        Self::Void,
        Self::Finder,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::VsCode => "VS Code",
            Self::Cursor => "Cursor",
            Self::Zed => "Zed",
            Self::Windsurf => "Windsurf",
            Self::Antigravity => "Antigravity",
            Self::Void => "Void",
            Self::Finder => "Finder",
        }
    }

    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::VsCode => "code",
            Self::Cursor => "cursor",
            Self::Zed => "zed",
            Self::Windsurf => "windsurf",
            Self::Antigravity => "agy",
            Self::Void => "void",
            Self::Finder => "open",
        }
    }

    pub(crate) fn app_bundle_name(self) -> Option<&'static str> {
        match self {
            Self::VsCode => Some("Visual Studio Code"),
            Self::Cursor => Some("Cursor"),
            Self::Zed => Some("Zed"),
            Self::Windsurf => Some("Windsurf"),
            Self::Antigravity => Some("Antigravity"),
            Self::Void => Some("Void"),
            Self::Finder => None,
        }
    }

    pub(crate) fn legacy_editor(self) -> Option<crate::models::ExternalEditor> {
        crate::models::ExternalEditor::ALL
            .into_iter()
            .find(|editor| editor.command() == self.command() && editor.label() == self.label())
    }
}

pub(crate) fn external_ide_command_args(
    ide: ExternalIde,
    path: &Path,
    line: Option<usize>,
) -> (&'static str, Vec<String>) {
    let display = path.display().to_string();
    match (ide, line.filter(|&l| l >= 1)) {
        (
            ExternalIde::VsCode
            | ExternalIde::Cursor
            | ExternalIde::Windsurf
            | ExternalIde::Antigravity
            | ExternalIde::Void,
            Some(line),
        ) => (
            ide.command(),
            vec!["-g".to_string(), format!("{display}:{line}")],
        ),
        (ExternalIde::Zed, Some(line)) => (ide.command(), vec![format!("{display}:{line}")]),
        (ExternalIde::Finder, Some(_)) => (ide.command(), vec!["-R".to_string(), display]),
        (_, None) => (ide.command(), vec![display]),
    }
}

pub(crate) fn open_in_external_ide(
    path: &Path,
    ide: ExternalIde,
    line: Option<usize>,
) -> Result<()> {
    if !path.exists() {
        anyhow::bail!(tf!("{path} が見つかりません", path = path.display()));
    }
    let (program, args) = external_ide_command_args(ide, path, line);
    let mut command = Command::new(program);
    command.args(&args);
    if let Ok(output) = crate::exec::run_command_with_timeout(&mut command, Duration::from_secs(5))
    {
        if output.status.success() {
            return Ok(());
        }
    }
    if let Some(app) = ide.app_bundle_name() {
        let mut fallback = Command::new("open");
        fallback.args(["-a", app]).arg(path);
        let fb_output =
            crate::exec::run_command_with_timeout(&mut fallback, Duration::from_secs(5))
                .map_err(|e| anyhow!("{}: {e}", ide.label()))?;
        if fb_output.status.success() {
            return Ok(());
        }
    }
    anyhow::bail!(tf!("{editor} を起動できませんでした", editor = ide.label()));
}

fn truncate_utf8_prefix(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Format a file-and-line code block ready to send into an active agent terminal.
pub(crate) fn format_code_context_for_agent(
    path: &Path,
    start_line: usize,
    end_line: usize,
    snippet: &str,
    note: Option<&str>,
) -> String {
    let start = start_line.max(1);
    let end = end_line.max(start);
    let body = truncate_utf8_prefix(
        snippet.trim_end_matches('\n'),
        MAX_CODE_CONTEXT_SNIPPET_BYTES,
    );
    let mut out = format!("```{}:{start}-{end}\n{body}\n```", path.display());
    if let Some(note) = note.map(str::trim).filter(|n| !n.is_empty()) {
        out.push('\n');
        out.push_str(note);
    }
    out
}

/// Extract the most recent compiler, test, or runtime error block from terminal scrollback.
pub(crate) fn extract_recent_terminal_error(scrollback: &str) -> Option<String> {
    let plain = strip_terminal_escapes(scrollback);
    let lines: Vec<&str> = plain.lines().collect();
    let window_start = lines.len().saturating_sub(MAX_TERMINAL_ERROR_SCAN_LINES);
    let window = &lines[window_start..];
    let is_error_head = |line: &str| {
        let trimmed = line.trim_start();
        trimmed.starts_with("error[")
            || trimmed.starts_with("error:")
            || trimmed.starts_with("Error:")
            || trimmed.contains("panicked at")
            || trimmed.starts_with("FAILED")
            || trimmed.contains(" FAILED")
            || trimmed.starts_with("FAIL ")
            || trimmed.starts_with("Traceback (most recent call last)")
            || trimmed.starts_with("npm ERR!")
            || trimmed.contains("ERR!")
            || trimmed.contains("エラー:")
            || trimmed.contains("エラー[")
            || trimmed.starts_with("エラー")
            || trimmed.contains("失敗しました")
    };
    let start_idx = window.iter().rposition(|line| is_error_head(line))?;
    let joined = window[start_idx..]
        .iter()
        .copied()
        .take(25)
        .collect::<Vec<_>>()
        .join("\n");
    let trimmed = truncate_utf8_prefix(joined.trim(), MAX_TERMINAL_ERROR_BYTES);
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// The agents a parallel run can be made of: every one a session can start
/// with. The sheet ticks and the launch runs this one list, so an agent on
/// offer is never left out of the run (change 393).
pub(crate) fn arena_candidates() -> impl Iterator<Item = crate::CliProvider> {
    crate::launch_menu::WORKSPACE_LAUNCH_CHOICES
        .into_iter()
        .filter_map(crate::cli_provider_for_agent)
}

/// Canonical deduplicated list of providers for parallel arena launch (empty if < 2).
pub(crate) fn parallel_arena_agents(selected: &[crate::CliProvider]) -> Vec<crate::CliProvider> {
    let out: Vec<_> = arena_candidates()
        .filter(|candidate| selected.contains(candidate))
        .collect();
    if out.len() < 2 {
        Vec::new()
    } else {
        out
    }
}

/// Deterministic per-agent branch name for an isolated parallel arena worktree.
pub(crate) fn arena_worktree_branch_name(
    base_branch: &str,
    provider: crate::CliProvider,
) -> String {
    let base = base_branch.trim().trim_end_matches('/');
    let prefix = if base.is_empty() { "arena" } else { base };
    let suffix = match provider {
        crate::CliProvider::Claude => "claude",
        crate::CliProvider::Codex => "codex",
        crate::CliProvider::Gemini => "gemini",
        crate::CliProvider::OpenCode => "opencode",
        crate::CliProvider::Grok => "grok",
    };
    format!("{prefix}-{suffix}")
}

/// One of Operon's own files beside its store, read whole and parsed: `Some`
/// when it is there and holds a `T`; `None` when it is missing, empty, could
/// not be read, or cannot be used — and, in that last case, where its bytes
/// went.
///
/// A file that could not be used used to read as nothing and stay where it
/// was, and the next save wrote that nothing over it: the accounts, launch
/// settings or hook switch a person had set were gone, with no copy and
/// nothing said (change 337). One that was read and is past its ceiling or is
/// not a `T` is moved aside first, as `load_store_safely` moves the store and
/// `load_diff_comments_reporting` the review notes, so the default that follows
/// is honest rather than destructive. One that could not be opened or read is
/// left where it is: an I/O error says nothing about the bytes, and the next
/// start may read them. A move that fails leaves the bytes where they were and
/// reports no copy.
pub(crate) fn read_sidecar_or_set_aside<T: serde::de::DeserializeOwned>(
    path: &Path,
    max_bytes: u64,
) -> (Option<T>, Option<PathBuf>) {
    let Ok(file) = fs::File::open(path) else {
        return (None, None);
    };
    let mut raw = Vec::new();
    let Ok(read) = file.take(max_bytes.saturating_add(1)).read_to_end(&mut raw) else {
        return (None, None);
    };
    if read as u64 <= max_bytes {
        if let Ok(value) = serde_json::from_slice::<T>(&raw) {
            return (Some(value), None);
        }
        // An empty file is a first save that was interrupted, not settings
        // that stopped parsing. There is nothing in it to keep.
        if raw.iter().all(u8::is_ascii_whitespace) {
            return (None, None);
        }
    }
    let aside = path.with_extension(format!("unreadable-{}.json", Uuid::new_v4().simple()));
    match fs::rename(path, &aside) {
        Ok(()) => (None, Some(aside)),
        Err(_) => (None, None),
    }
}

/// The notice, followed by what a person is told when one of Operon's own files
/// could not be used and was moved aside (change 337).
pub(crate) fn with_set_aside_notice(notice: Option<String>, aside: &Path) -> Option<String> {
    let warning = tf!(
        "Operon の設定ファイルを読めなかったため、{path} に退避しました。この設定は既定の内容から始まります。",
        path = aside.display()
    );
    Some(match notice {
        Some(existing) => format!("{existing} {warning}"),
        None => warning,
    })
}

/// Path to `project-appearance.json` beside `store-v2.json` (change 406).
pub(crate) fn project_appearance_path(data_file: &Path) -> PathBuf {
    data_file
        .parent()
        .unwrap_or(Path::new("."))
        .join(PROJECT_APPEARANCE_FILE_NAME)
}

/// Directory beside `store-v2.json` storing normalized custom uploaded icons.
pub(crate) fn custom_icons_directory(data_file: &Path) -> PathBuf {
    data_file
        .parent()
        .unwrap_or(Path::new("."))
        .join(CUSTOM_ICONS_DIRECTORY)
}

/// Accepts only flat, safe ASCII `.png` file names inside `custom-icons/`.
pub(crate) fn is_safe_custom_icon_file_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.len() <= 80
        && name.ends_with(".png")
        && !name.contains("..")
        && !name.contains('/')
        && !name.contains('\\')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

pub(crate) fn load_project_appearance_reporting(
    data_file: &Path,
) -> (ProjectAppearanceStore, Option<PathBuf>) {
    let path = project_appearance_path(data_file);
    let (loaded, aside) = read_sidecar_or_set_aside::<ProjectAppearanceStore>(
        &path,
        PROJECT_APPEARANCE_FILE_MAX_BYTES,
    );
    (loaded.unwrap_or_default(), aside)
}

pub(crate) fn save_project_appearance(
    data_file: &Path,
    store: &ProjectAppearanceStore,
) -> Result<()> {
    let path = project_appearance_path(data_file);
    let json = serde_json::to_vec_pretty(store)?;
    crate::store::write_file_atomically(&path, &json)?.accept_best_effort_dir_sync();
    Ok(())
}

pub(crate) fn load_custom_icon_bytes_map(
    data_file: &Path,
    store: &ProjectAppearanceStore,
) -> HashMap<String, Vec<u8>> {
    let dir = custom_icons_directory(data_file);
    let mut map = HashMap::new();
    for item in store.items.values() {
        let Some(ItemIcon::Custom(name)) = &item.icon else {
            continue;
        };
        if !is_safe_custom_icon_file_name(name) || map.contains_key(name) {
            continue;
        }
        let path = dir.join(name);
        let Ok(file) = fs::File::open(&path) else {
            continue;
        };
        let mut raw = Vec::new();
        if file
            .take(CUSTOM_ICON_UPLOAD_MAX_BYTES.saturating_add(1))
            .read_to_end(&mut raw)
            .is_ok()
            && (raw.len() as u64) <= CUSTOM_ICON_UPLOAD_MAX_BYTES
            && !raw.is_empty()
        {
            map.insert(name.clone(), raw);
        }
    }
    map
}

pub(crate) const MAX_DECODED_IMAGE_DIMENSION: u32 = 8192;
pub(crate) const MAX_DECODED_IMAGE_ALLOC_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const MAX_MARKDOWN_ASSETS_TOTAL_BYTES: usize = 128 * 1024 * 1024;

/// Decode an untrusted image buffer with strict header dimension and allocation limits
/// so decompression bombs cannot exhaust host memory.
pub(crate) fn decode_image_bounded(bytes: &[u8]) -> Result<image::DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| anyhow!("unrecognized image format"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DECODED_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_DECODED_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_DECODED_IMAGE_ALLOC_BYTES);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|err| anyhow!("bounded image decode failed: {err}"))
}

/// Reads an image file (PNG/JPEG/WebP/GIF, <= 10 MiB), center-crops it to a
/// square, resizes to 128×128, applies an antialiased rounded-square alpha
/// mask matching bundled icons, and returns encoded PNG bytes.
pub(crate) fn read_and_normalize_custom_icon(source: &Path) -> Result<Vec<u8>> {
    let file = fs::File::open(source)?;
    let mut raw = Vec::new();
    file.take(CUSTOM_ICON_UPLOAD_MAX_BYTES.saturating_add(1))
        .read_to_end(&mut raw)?;
    if (raw.len() as u64) > CUSTOM_ICON_UPLOAD_MAX_BYTES {
        anyhow::bail!(tr("画像ファイルは 10 MB 以下にしてください。"));
    }
    let decoded = decode_image_bounded(&raw).map_err(|_| {
        anyhow!(tr(
            "対応していない画像形式です（PNG / JPEG / WebP / GIF）。"
        ))
    })?;
    let (w, h) = (decoded.width(), decoded.height());
    if w == 0 || h == 0 || w > CUSTOM_ICON_MAX_DIMENSION || h > CUSTOM_ICON_MAX_DIMENSION {
        anyhow::bail!(tr("画像のサイズが大きすぎます。"));
    }
    let side = w.min(h);
    let x = (w - side) / 2;
    let y = (h - side) / 2;
    let cropped = decoded.crop_imm(x, y, side, side);
    let mut rgba = cropped
        .resize_exact(
            CUSTOM_ICON_NORMALIZED_SIZE,
            CUSTOM_ICON_NORMALIZED_SIZE,
            image::imageops::FilterType::Lanczos3,
        )
        .into_rgba8();
    apply_rounded_square_mask(&mut rgba, 28.6);
    let mut out = Vec::new();
    let dynamic = image::DynamicImage::ImageRgba8(rgba);
    dynamic.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)?;
    Ok(out)
}

/// Only the pixels of a normalized icon, with no file metadata. Reject a
/// replaced or malformed sidecar before allocating a full-size pixel buffer.
pub(crate) fn remote_icon_thumbnail(png: &[u8]) -> Option<Vec<u8>> {
    let reader =
        image::ImageReader::with_format(std::io::Cursor::new(png), image::ImageFormat::Png);
    if reader.into_dimensions().ok()? != (CUSTOM_ICON_NORMALIZED_SIZE, CUSTOM_ICON_NORMALIZED_SIZE)
    {
        return None;
    }
    let icon = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let mut out = std::io::Cursor::new(Vec::new());
    icon.thumbnail(36, 36)
        .into_rgba8()
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

fn apply_rounded_square_mask(img: &mut image::RgbaImage, radius: f32) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let half_w = w * 0.5;
    let half_h = h * 0.5;
    let inner_w = (half_w - radius).max(0.0);
    let inner_h = (half_h - radius).max(0.0);
    for (px, py, pixel) in img.enumerate_pixels_mut() {
        let dx = (px as f32 + 0.5 - half_w).abs() - inner_w;
        let dy = (py as f32 + 0.5 - half_h).abs() - inner_h;
        let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
        let inside = dx.max(dy).min(0.0);
        let sdf = outside + inside - radius;
        let coverage = (0.5 - sdf).clamp(0.0, 1.0);
        let next_alpha = (f32::from(pixel[3]) * coverage).round().clamp(0.0, 255.0) as u8;
        pixel[3] = next_alpha;
    }
}

pub(crate) fn save_custom_icon_bytes(
    data_file: &Path,
    item_id: Uuid,
    png_bytes: &[u8],
) -> Result<String> {
    let dir = custom_icons_directory(data_file);
    fs::create_dir_all(&dir)?;
    let digest = sha256_hex(png_bytes);
    let file_name = format!("{}-{}.png", item_id.simple(), &digest[..8]);
    let path = dir.join(&file_name);
    crate::store::write_file_atomically(&path, png_bytes)?.accept_best_effort_dir_sync();
    Ok(file_name)
}

pub(crate) fn remove_custom_icon_file(data_file: &Path, file_name: &str) {
    if !is_safe_custom_icon_file_name(file_name) {
        return;
    }
    let path = custom_icons_directory(data_file).join(file_name);
    let _ = fs::remove_file(path);
}
