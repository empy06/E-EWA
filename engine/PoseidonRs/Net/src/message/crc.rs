/// `CRCCalculator::CRC`, which ends each packet: CRC-32 with the highest bit first, so it is not
/// the one of zlib.
pub fn crc(data: &[u8]) -> u32 {
    let mut crc = !0;
    // Eight bytes at a time, each with a table of its own.
    let mut chunks = data.chunks_exact(8);
    for chunk in &mut chunks {
        let head = crc ^ u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let [a, b, c, d] = head.to_be_bytes().map(usize::from);
        crc = TABLES[7][a] ^ TABLES[6][b] ^ TABLES[5][c] ^ TABLES[4][d];
        let [a, b, c, d] = [chunk[4], chunk[5], chunk[6], chunk[7]].map(usize::from);
        crc ^= TABLES[3][a] ^ TABLES[2][b] ^ TABLES[1][c] ^ TABLES[0][d];
    }
    for &byte in chunks.remainder() {
        crc = crc << 8 ^ TABLES[0][usize::from((crc >> 24) as u8 ^ byte)];
    }
    !crc
}

/// `TABLES[n][byte]` is what `byte` with `n` zeros after it adds.
static TABLES: [[u32; 256]; 8] = {
    let mut tables = [[0; 256]; 8];
    let mut byte = 0;
    while byte < 256 {
        let mut crc = (byte as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 0x8000_0000 == 0 { crc << 1 } else { crc << 1 ^ 0x04c1_1db7 };
            bit += 1;
        }
        tables[0][byte] = crc;
        byte += 1;
    }
    let mut n = 1;
    while n < 8 {
        let mut byte = 0;
        while byte < 256 {
            let before = tables[n - 1][byte];
            tables[n][byte] = before << 8 ^ tables[0][(before >> 24) as usize];
            byte += 1;
        }
        n += 1;
    }
    tables
};
