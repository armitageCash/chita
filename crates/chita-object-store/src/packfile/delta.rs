//! Delta compression using zstd with dictionary.

use chita_core::error::{ChitaError, Result};
use zstd::stream::{Encoder, Decoder};
use std::io::{Read, Write};

/// Compute a zstd-compressed delta between base and target data.
/// Uses base as a dictionary for compression.
pub fn compute_delta(base: &[u8], target: &[u8]) -> Result<Vec<u8>> {
    if base.is_empty() {
        return Err(ChitaError::InvalidObject("Base data cannot be empty for delta".to_string()));
    }
    
    // Create dictionary from base
    let dictionary = base;
    
    // Compress target using base as dictionary
    let mut encoder = Encoder::with_dictionary(Vec::new(), 3, dictionary).map_err(|e| {
        ChitaError::StorageError(format!("Failed to create zstd encoder: {}", e))
    })?;
    
    encoder.write_all(target).map_err(ChitaError::Io)?;
    let compressed = encoder.finish().map_err(|e| {
        ChitaError::StorageError(format!("Failed to finish zstd compression: {}", e))
    })?;
    
    Ok(compressed)
}

/// Apply a zstd-compressed delta to reconstruct target from base.
pub fn apply_delta(base: &[u8], delta: &[u8]) -> Result<Vec<u8>> {
    if base.is_empty() {
        return Err(ChitaError::InvalidObject("Base data cannot be empty for delta apply".to_string()));
    }
    
    // Create dictionary from base
    let dictionary = base;
    
    // Decompress delta using base as dictionary
    let mut decoder = Decoder::with_dictionary(delta, dictionary).map_err(|e| {
        ChitaError::StorageError(format!("Failed to create zstd decoder: {}", e))
    })?;
    
    let mut result = Vec::new();
    decoder.read_to_end(&mut result).map_err(ChitaError::Io)?;
    
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_delta_apply() {
        let base = b"hello world";
        let target = b"hello world!";
        
        let delta = compute_delta(base, target).unwrap();
        let reconstructed = apply_delta(base, &delta).unwrap();
        
        assert_eq!(reconstructed, target);
    }

    #[test]
    fn test_compute_delta_same_data() {
        let base = vec![b'a'; 1024];
        let target = vec![b'a'; 1024];
        
        let delta = compute_delta(&base, &target).unwrap();
        let reconstructed = apply_delta(&base, &delta).unwrap();
        
        assert_eq!(reconstructed, target);
        // Delta should be very small for identical data
        assert!(delta.len() < target.len());
    }

    #[test]
    fn test_compute_delta_larger_target() {
        let base = b"hello";
        let target = b"hello world this is a much longer string";
        
        let delta = compute_delta(base, target).unwrap();
        let reconstructed = apply_delta(base, &delta).unwrap();
        
        assert_eq!(reconstructed, target);
    }

    #[test]
    fn test_compute_delta_empty_base_error() {
        let result = compute_delta(b"", b"target");
        assert!(result.is_err());
    }

    #[test]
    fn test_apply_delta_empty_base_error() {
        let result = apply_delta(b"", b"delta");
        assert!(result.is_err());
    }

    #[test]
    fn test_delta_round_trip_binary() {
        let base = vec![0x42; 1000];
        let mut target = base.clone();
        target[500] = 0x24; // Change one byte
        
        let delta = compute_delta(&base, &target).unwrap();
        let reconstructed = apply_delta(&base, &delta).unwrap();
        
        assert_eq!(reconstructed, target);
    }
}