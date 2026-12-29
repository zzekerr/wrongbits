struct Bits {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, n: u32) {
        self.acc |= v << self.n;
        self.n += n;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    fn code(&mut self, v: u32, n: u32) {
        self.put(v.reverse_bits() >> (32 - n), n);
    }

    fn symbol(&mut self, s: u32) {
        match s {
            0..=143 => self.code(48 + s, 8),
            144..=255 => self.code(256 + s, 9),
            256..=279 => self.code(s - 256, 7),
            _ => self.code(s - 88, 8),
        }
    }

    fn copy(&mut self, len: usize, dist: usize) {
        let l = len as u32 - 3;
        if len == 258 {
            self.symbol(285);
        } else if l < 8 {
            self.symbol(257 + l);
        } else {
            let e = l.ilog2() - 2;
            self.symbol(257 + 4 * e + (l >> e));
            self.put(l & ((1 << e) - 1), e);
        }
        let d = dist as u32 - 1;
        if d < 4 {
            self.code(d, 5);
        } else {
            let e = d.ilog2() - 1;
            self.code(2 * e + (d >> e), 5);
            self.put(d & ((1 << e) - 1), e);
        }
    }
}

// lado e cima
fn deflate(raw: &[u8], row: usize) -> Vec<u8> {
    let mut b = Bits { out: vec![0x78, 1], acc: 0, n: 0 };
    b.put(3, 3);
    let mut i = 0;
    while i < raw.len() {
        let max = (raw.len() - i).min(258);
        let run = |d: usize| {
            let max = if d > i || d > 32768 { 0 } else { max };
            (0..max).take_while(|k| raw[i + k] == raw[i + k - d]).count()
        };
        let (len, dist) = [(run(3), 3), (run(row), row)].into_iter().max_by_key(|m| m.0).unwrap();
        if len > 3 {
            b.copy(len, dist);
            i += len;
        } else {
            b.symbol(raw[i] as u32);
            i += 1;
        }
    }
    b.symbol(256);
    b.put(0, 7);
    let (mut lo, mut hi) = (1u32, 0u32);
    for &v in raw {
        lo = (lo + v as u32) % 65521;
        hi = (hi + lo) % 65521;
    }
    b.out.extend((hi << 16 | lo).to_be_bytes());
    b.out
}

fn chunk(out: &mut Vec<u8>, name: &[u8], data: &[u8]) {
    let table: [u32; 256] = std::array::from_fn(|i| {
        (0..8).fold(i as u32, |c, _| if c & 1 == 1 { 0xedb88320 ^ c >> 1 } else { c >> 1 })
    });
    let crc = name.iter().chain(data).fold(!0u32, |c, &v| table[(c as u8 ^ v) as usize] ^ c >> 8);
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(name);
    out.extend(data);
    out.extend((!crc).to_be_bytes());
}

pub fn png(px: &[u32], w: usize) -> Vec<u8> {
    let mut raw = Vec::with_capacity(px.len() * 3 + px.len() / w);
    for row in px.chunks(w) {
        raw.push(0);
        for c in row {
            raw.extend(&c.to_be_bytes()[1..]);
        }
    }
    let mut head = Vec::new();
    head.extend((w as u32).to_be_bytes());
    head.extend(((px.len() / w) as u32).to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &deflate(&raw, w * 3 + 1));
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small() {
        let p = png(&[0xff0000, 0xff0000, 0x00ff00, 0x0000ff], 2);
        assert_eq!(&p[12..24], b"IHDR\0\0\0\x02\0\0\0\x02");
        assert_eq!(&p[p.len() - 8..], b"IEND\xae\x42\x60\x82");
        let flat = png(&vec![0x101420; 640 * 480], 640);
        assert!(flat.len() < 10000);
    }
}
