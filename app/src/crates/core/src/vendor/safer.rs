//! The Bluetooth core specification's legacy authentication functions E1
//! and E21 (Vol 2, Part H), both built on the SAFER+ block cipher. Some
//! makers' earbuds use them for a login with a fixed key: the earbuds and
//! the app each prove they know the function by answering the other's
//! random challenge ([`super::xiaomi`], [`super::jieli`]). Nothing here is
//! secret; the tables are computed from the specification's definitions.

/// Positions where a round key is XORed in first (and added in its second
/// half), and where the substitution takes the exponential
const XOR_FIRST: [bool; 16] = {
    let mut x = [false; 16];
    let mut i = 0;
    while i < 16 {
        x[i] = matches!(i % 4, 0 | 3);
        i += 1;
    }
    x
};

/// 45^i mod 257, with 256 kept as 0
const EXP: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut x: u32 = 1;
    let mut i = 0;
    while i < 256 {
        t[i] = (x % 256) as u8;
        x = x * 45 % 257;
        i += 1;
    }
    t
};

/// The inverse of [`EXP`]
const LOG: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        t[EXP[i] as usize] = i as u8;
        i += 1;
    }
    t
};

/// The bias vectors of round keys 2 to 17 (index 0 is key 2)
const BIAS: [[u8; 16]; 16] = {
    let mut b = [[0u8; 16]; 16];
    let mut p = 2;
    while p <= 17 {
        let mut i = 0;
        while i < 16 {
            b[p - 2][i] = EXP[EXP[(17 * p + i + 1) % 256] as usize];
            i += 1;
        }
        p += 1;
    }
    b
};

/// The permutation between the layers of the linear transform
const SHUFFLE: [usize; 16] = [8, 11, 12, 15, 2, 1, 6, 5, 10, 9, 14, 13, 0, 7, 4, 3];

/// The 17 round keys of `key`
fn round_keys(key: &[u8; 16]) -> [[u8; 16]; 17] {
    let mut reg = [0u8; 17];
    reg[..16].copy_from_slice(key);
    reg[16] = key.iter().fold(0, |a, b| a ^ b);
    let mut keys = [[0u8; 16]; 17];
    keys[0] = *key;
    for p in 2..=17 {
        for r in &mut reg {
            *r = r.rotate_left(3);
        }
        for i in 0..16 {
            keys[p - 1][i] = reg[(p - 1 + i) % 17].wrapping_add(BIAS[p - 2][i]);
        }
    }
    keys
}

/// XOR where [`XOR_FIRST`], add elsewhere
fn mix_xor(s: &mut [u8; 16], k: &[u8; 16]) {
    for i in 0..16 {
        s[i] = if XOR_FIRST[i] { s[i] ^ k[i] } else { s[i].wrapping_add(k[i]) };
    }
}

/// Add where [`XOR_FIRST`], XOR elsewhere
fn mix_add(s: &mut [u8; 16], k: &[u8; 16]) {
    for i in 0..16 {
        s[i] = if XOR_FIRST[i] { s[i].wrapping_add(k[i]) } else { s[i] ^ k[i] };
    }
}

fn transform(s: &mut [u8; 16]) {
    for layer in 0..4 {
        for j in 0..8 {
            let (a, b) = (s[2 * j], s[2 * j + 1]);
            s[2 * j] = a.wrapping_mul(2).wrapping_add(b);
            s[2 * j + 1] = a.wrapping_add(b);
        }
        if layer < 3 {
            let old = *s;
            for i in 0..16 {
                s[i] = old[SHUFFLE[i]];
            }
        }
    }
}

/// SAFER+ with 8 rounds: Ar, or Ar' (`feed`) where the input is mixed in
/// again before round 3
fn ar(key: &[u8; 16], input: &[u8; 16], feed: bool) -> [u8; 16] {
    let k = round_keys(key);
    let mut s = *input;
    for r in 0..8 {
        if feed && r == 2 {
            mix_xor(&mut s, input);
        }
        mix_xor(&mut s, &k[2 * r]);
        for i in 0..16 {
            s[i] = if XOR_FIRST[i] { EXP[usize::from(s[i])] } else { LOG[usize::from(s[i])] };
        }
        mix_add(&mut s, &k[2 * r + 1]);
        transform(&mut s);
    }
    mix_xor(&mut s, &k[16]);
    s
}

/// The address repeated over 16 bytes
fn spread(addr: &[u8; 6]) -> [u8; 16] {
    std::array::from_fn(|i| addr[i % 6])
}

/// E1: the 16 bytes from `key`, `rand` and the address `addr` (its first 4
/// are SRES, the rest ACO)
pub fn e1(key: &[u8; 16], rand: &[u8; 16], addr: &[u8; 6]) -> [u8; 16] {
    const OFFSET: [u8; 8] = [233, 229, 223, 193, 179, 167, 149, 131];
    let t = ar(key, rand, false);
    let a = spread(addr);
    let v: [u8; 16] = std::array::from_fn(|i| (t[i] ^ rand[i]).wrapping_add(a[i]));
    let offset_key: [u8; 16] = std::array::from_fn(|i| {
        let o = OFFSET[i % 8];
        if matches!(i, 0 | 2 | 4 | 6 | 9 | 11 | 13 | 15) { key[i].wrapping_add(o) } else { key[i] ^ o }
    });
    ar(&offset_key, &v, true)
}

/// E21: the key from `rand` and the address `addr`
pub fn e21(rand: &[u8; 16], addr: &[u8; 6]) -> [u8; 16] {
    let mut key = *rand;
    key[15] ^= 6;
    ar(&key, &spread(addr), true)
}

/// 16 bytes for a challenge: unpredictable enough, as nothing secret rests
/// on them
pub fn challenge() -> [u8; 16] {
    use std::hash::{BuildHasher, Hasher};
    let half = |n: u64| {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(n);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        h.finish().to_le_bytes()
    };
    let mut c = [0u8; 16];
    c[..8].copy_from_slice(&half(1));
    c[8..].copy_from_slice(&half(2));
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes<const N: usize>(s: &str) -> [u8; N] {
        let v: Vec<u8> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect();
        v.try_into().unwrap()
    }

    #[test]
    fn tables() {
        assert_eq!((EXP[0], EXP[1], EXP[128], LOG[0], LOG[1]), (1, 45, 0, 128, 0));
        assert_eq!(BIAS[0], bytes("4697B1BAA3B7100AC537B3C95A28AC64"));
        assert_eq!(BIAS[1], bytes("ECABAAC66795580DF89AF66E66DC053D"));
        assert_eq!(BIAS[15], bytes("884697B1BAA3B7100AC537B3C95A28AC"));
    }

    #[test]
    fn e1_of_the_specifications_sample() {
        assert_eq!(e1(&[0; 16], &[0; 16], &[0; 6]), bytes("056C0FE648AFCDD4BD40FEF76693B113"));
    }

    #[test]
    fn round_keys() {
        let mut key: [u8; 16] = bytes("9762E8A1836D32CC4B7B8605C553545F");
        key[15] ^= 6;
        let k = super::round_keys(&key);
        assert_eq!(k[1], bytes("59DEBED60E487664A06BDBF7F4CA7688"));
        assert_eq!(k[2], bytes("26138A21F3C82AEB99DB67427B322622"));
    }

    /// Answers captured from real earbuds, and their makers' published ones
    #[test]
    fn e21_and_e1_with_fixed_inputs() {
        let addr = [0x11, 0x22, 0x33, 0x33, 0x22, 0x11];
        for (rand, answer) in [
            ("9762E8A1836D32CC4B7B8605C553545F", "F7FE2D0211BAB715EFE4C33AC740574D"),
            ("385C2AECB03BFB32AF3C54EC18DB5C02", "99A16782B8E05DF000099BC2CB3417BF"),
            ("1AFE43FBFAAA3AFB29D1E6053C7C9475", "F011CCD271C9D429D14BD4887D825611"),
            ("FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF", "F26249F9A7BC42731FEB945FD9E8D06F"),
        ] {
            assert_eq!(e21(&bytes(rand), &addr), bytes::<16>(answer), "{rand}");
        }
        let key = bytes("06775F87918DD423005DF1D8CF0C142B");
        for (rand, answer) in [
            ("ABB2CDC69BB454110E827441213DDC87", "61721F97C869523CCCE093D7F849CA02"),
            ("67C6697351FF4AEC29CDBAABF2FBE346", "023A02126FA284879236E9DA27BA0B8D"),
            ("1439E36F5CB18111A44538232A5F9EE5", "F050C81C51DEA64ADBC55AE692729B0C"),
        ] {
            assert_eq!(e1(&key, &bytes(rand), &addr), bytes::<16>(answer), "{rand}");
        }
    }

    #[test]
    fn challenges_differ() {
        assert_ne!(challenge(), challenge());
    }
}
