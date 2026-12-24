use crate::crypto::{Hash, tagged_hash};

/// Merkle root of a list of hashes. Lets a light node check that a transaction
/// is in a block without downloading the block.
///
/// Leaves, inner nodes and the root use different tags, and the root covers the
/// number of leaves. So a node can never be passed off as a leaf, and no two
/// lists share a root. An odd node moves up unchanged instead of being paired
/// with itself, which would let two different lists collide.
pub fn merkle_root(leaves: &[Hash]) -> Hash {
    let mut level: Vec<Hash> = leaves
        .iter()
        .map(|leaf| tagged_hash("KISI-v1/merkle-leaf", &[leaf]))
        .collect();
    while level.len() > 1 {
        level = level
            .chunks(2)
            .map(|pair| match pair {
                [left, right] => tagged_hash("KISI-v1/merkle-node", &[left, right]),
                [odd] => *odd,
                _ => unreachable!("chunks of two"),
            })
            .collect();
    }
    let top = level.first().copied().unwrap_or_default();
    let count = (leaves.len() as u64).to_le_bytes();
    tagged_hash("KISI-v1/merkle-root", &[&count, &top])
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    #[test]
    fn similar_lists_have_different_roots() {
        let [a, b, c] = [[1; 32], [2; 32], [3; 32]];
        let inner = tagged_hash("KISI-v1/merkle-node", &[&a, &b]);
        let lists: [&[Hash]; 10] = [
            &[],
            &[[0; 32]],
            &[a],
            &[a, a],
            &[a, b],
            &[b, a],
            &[a, b, c],
            &[a, b, c, c],
            &[inner],
            &[inner, c],
        ];
        let roots: BTreeSet<_> = lists.iter().map(|list| merkle_root(list)).collect();
        assert_eq!(roots.len(), lists.len());
    }
}
