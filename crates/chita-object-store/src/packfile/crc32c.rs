//! CRC32C hardware-accelerated implementation.

use crc32c::crc32c as crc32c_calculate;

/// Compute CRC32C of data using hardware acceleration (SSE4.2/ARM NEON).
pub fn crc32c(data: &[u8]) -> u32 {
    crc32c_calculate(data)
}

/// Streaming CRC32C hasher for incremental computation.
pub struct Crc32cHasher {
    crc: u32,
}

impl Crc32cHasher {
    /// Create a new hasher.
    pub fn new() -> Self {
        Self { crc: 0 }
    }

    /// Update the hash with more data.
    pub fn update(&mut self, data: &[u8]) {
        // crc32c crate supports incremental via crc32c_append
        self.crc = crc32c::crc32c_append(self.crc, data);
    }

    /// Finalize and return the CRC32C value.
    pub fn finalize(self) -> u32 {
        self.crc
    }
}

impl Default for Crc32cHasher {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crc32c_empty() {
        assert_eq!(crc32c(b""), 0);
    }

    #[test]
    fn test_crc32c_known_values() {
        // Known CRC32C test vectors
        assert_eq!(crc32c(b"123456789"), 0xE3069283);
        assert_eq!(crc32c(b"hello world"), 0xC99465AA);
    }

    #[test]
    fn test_crc32c_incremental() {
        let mut hasher = Crc32cHasher::new();
        hasher.update(b"hello");
        hasher.update(b" ");
        hasher.update(b"world");
        assert_eq!(hasher.finalize(), crc32c(b"hello world"));
    }

    #[test]
    fn test_crc32c_different_data() {
        let crc1 = crc32c(b"data 1");
        let crc2 = crc32c(b"data 2");
        assert_ne!(crc1, crc2);
    }

    #[test]
    fn test_crc32c_single_bit_change() {
        let data1 = vec![0x42; 100];
        let mut data2 = data1.clone();
        data2[50] ^= 0x01; // Flip one bit
        
        let crc1 = crc32c(&data1);
        let crc2 = crc32c(&data2);
        
        assert_ne!(crc1, crc2, "Single bit change should produce different CRC");
    }
}