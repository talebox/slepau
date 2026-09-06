use std::{
	collections::hash_map::DefaultHasher,
	hash::{Hash, Hasher},
};

const CONSONANTS: &[u8] = b"bdfghjklmnprstvz";
const VOWELS: &[u8] = b"aiou";

/// Convert a u16 to a 5-character proquint string (e.g., "bafoj")
pub fn u16_to_proquint(val: u16) -> String {
	let mut s = String::with_capacity(5);
	let val = val as usize;
	s.push(CONSONANTS[(val >> 12) & 0x0F] as char);
	s.push(VOWELS[(val >> 10) & 0x03] as char);
	s.push(CONSONANTS[(val >> 6) & 0x0F] as char);
	s.push(VOWELS[(val >> 4) & 0x03] as char);
	s.push(CONSONANTS[val & 0x0F] as char);
	s
}

/// Convert a u32 to a 11-character proquint string (e.g., "bafoj_bafoj")
pub fn u32_to_proquint(val: u32) -> String {
	let high = (val >> 16) as u16;
	let low = (val & 0xFFFF) as u16;
	format!("{}_{}", u16_to_proquint(high), u16_to_proquint(low))
}

/// Parse a 5-character proquint string back to u16
pub fn proquint_to_u16(s: &str) -> Option<u16> {
	if s.len() != 5 {
		return None;
	}

	let chars: Vec<char> = s.chars().collect();
	let mut val: u16 = 0;

	// Pattern: CVCCV (consonant-vowel-consonant-consonant-vowel... wait, it's CVCVC)
	// Actually: C V C V C
	let c0 = consonant_index(chars[0])?;
	let v0 = vowel_index(chars[1])?;
	let c1 = consonant_index(chars[2])?;
	let v1 = vowel_index(chars[3])?;
	let c2 = consonant_index(chars[4])?;

	val |= (c0 as u16) << 12;
	val |= (v0 as u16) << 10;
	val |= (c1 as u16) << 6;
	val |= (v1 as u16) << 4;
	val |= c2 as u16;

	Some(val)
}

/// Is `s` an 11-character proquint (`xxxxx_xxxxx`) — the shape of a
/// conversation id, whoever minted it?
pub fn is_u32_proquint(s: &str) -> bool {
	let Some((high, low)) = s.split_once('_') else {
		return false;
	};
	proquint_to_u16(high).is_some() && proquint_to_u16(low).is_some()
}

fn consonant_index(c: char) -> Option<u8> {
	CONSONANTS
		.iter()
		.position(|&x| x as char == c)
		.map(|i| i as u8)
}

fn vowel_index(c: char) -> Option<u8> {
	VOWELS.iter().position(|&x| x as char == c).map(|i| i as u8)
}

/// Hash a string (like "call_abc123") to a 5-character proquint
pub fn hash_str_to_proquint(s: &str) -> String {
	let mut hasher = DefaultHasher::new();
	s.hash(&mut hasher);
	let hash = hasher.finish();
	u16_to_proquint(hash as u16) // Take lower 16 bits
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_u16_proquint_roundtrip() {
		let test_values = [0u16, 1, 255, 256, 1000, 12345, 32768, 65535];
		for val in test_values {
			let pq = u16_to_proquint(val);
			assert_eq!(pq.len(), 5, "proquint should be 5 chars for {}", val);
			assert_eq!(
				proquint_to_u16(&pq),
				Some(val),
				"roundtrip failed for {} -> {}",
				val,
				pq
			);
		}
	}

	#[test]
	fn test_u16_proquint_known_values() {
		// 0 should be all first consonant and vowel: b-a-b-a-b
		assert_eq!(u16_to_proquint(0), "babab");
		// 65535 (0xFFFF) should be all last consonant and vowel: z-u-z-u-z
		assert_eq!(u16_to_proquint(65535), "zuzuz");
	}

	#[test]
	fn test_proquint_to_u16_invalid() {
		assert_eq!(proquint_to_u16(""), None);
		assert_eq!(proquint_to_u16("baba"), None); // Too short
		assert_eq!(proquint_to_u16("bababa"), None); // Too long
		assert_eq!(proquint_to_u16("xxxxx"), None); // Invalid chars
		assert_eq!(proquint_to_u16("aabab"), None); // Starts with vowel
	}

	#[test]
	fn test_hash_str_to_proquint_deterministic() {
		let id1 = hash_str_to_proquint("call_abc123");
		let id2 = hash_str_to_proquint("call_abc123");
		let id3 = hash_str_to_proquint("call_xyz789");

		assert_eq!(id1, id2, "Same input should produce same output");
		assert_eq!(id1.len(), 5, "Should be 5-char proquint");
		assert_eq!(id3.len(), 5, "Should be 5-char proquint");
		// id1 and id3 are likely different but could collide
	}

	#[test]
	fn test_hash_str_to_proquint_format() {
		let pq = hash_str_to_proquint("test_string");
		// Verify it follows CVCVC pattern
		let chars: Vec<char> = pq.chars().collect();
		assert!(CONSONANTS.contains(&(chars[0] as u8)));
		assert!(VOWELS.contains(&(chars[1] as u8)));
		assert!(CONSONANTS.contains(&(chars[2] as u8)));
		assert!(VOWELS.contains(&(chars[3] as u8)));
		assert!(CONSONANTS.contains(&(chars[4] as u8)));
	}

	#[test]
	fn test_u32_proquint() {
		let pq = u32_to_proquint(0);
		assert_eq!(pq, "babab_babab");

		let pq = u32_to_proquint(0xFFFFFFFF);
		assert_eq!(pq, "zuzuz_zuzuz");

		// 0x00010000 = high=1, low=0
		// u16_to_proquint(1) = "babad" (since 1 only sets the last consonant bit)
		let pq = u32_to_proquint(0x00010000);
		assert_eq!(pq, "babad_babab");
	}

	#[test]
	fn test_is_u32_proquint() {
		assert!(is_u32_proquint("babab_babab"));
		assert!(is_u32_proquint(&u32_to_proquint(0xDEADBEEF)));
		assert!(!is_u32_proquint("babab"));
		assert!(!is_u32_proquint("babab-babab"));
		assert!(!is_u32_proquint("babab_xxxxx"));
		assert!(!is_u32_proquint("babab_babab_babab"));
		assert!(!is_u32_proquint("anchor_test"));
		assert!(!is_u32_proquint(""));
	}
}
