//! RC4 (Rivest's alleged RC4, as RFC 6229 tests it): a key schedule over a
//! 256-byte state, then a keystream XORed over the data, so encrypting and
//! decrypting are the same call. TT Games' UE5 saves (LEGO Batman: Legacy of
//! the Dark Knight) are whole files encrypted this way with a static key.
//! Written from the public algorithm.

/// Bytes of the RC4 state: a permutation of every byte value.
const STATE_LEN: usize = 256;

/// XORs `data` in place with the RC4 keystream of `key`. An empty key leaves
/// `data` unchanged (no keystream can be built from it).
pub fn apply(key: &[u8], data: &mut [u8]) {
    if key.is_empty() {
        return;
    }
    let mut state = [0u8; STATE_LEN];
    for (index, slot) in state.iter_mut().enumerate() {
        *slot = index as u8;
    }
    let mut j = 0u8;
    for i in 0..STATE_LEN {
        j = j.wrapping_add(state[i]).wrapping_add(key[i % key.len()]);
        state.swap(i, usize::from(j));
    }
    let (mut i, mut j) = (0u8, 0u8);
    for byte in data {
        i = i.wrapping_add(1);
        j = j.wrapping_add(state[usize::from(i)]);
        state.swap(usize::from(i), usize::from(j));
        let index = state[usize::from(i)].wrapping_add(state[usize::from(j)]);
        *byte ^= state[usize::from(index)];
    }
}
