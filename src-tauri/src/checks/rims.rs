//! Which shells in a STEP file have a rim: an edge with a face on one side only. The mesh of a sound body can have small gaps
//! where its faces are drawn, so that says too little.

use std::collections::HashMap;

/// What leads from a shell to its edges.
const WAY: [&[u8]; 11] = [
    b"CLOSED_SHELL",
    b"OPEN_SHELL",
    b"ORIENTED_CLOSED_SHELL",
    b"ORIENTED_OPEN_SHELL",
    b"ADVANCED_FACE",
    b"FACE_SURFACE",
    b"ORIENTED_FACE",
    b"FACE_BOUND",
    b"FACE_OUTER_BOUND",
    b"EDGE_LOOP",
    b"ORIENTED_EDGE",
];

/// The entities on that way, with those that each names.
pub struct Rims(HashMap<u64, (bool, Vec<u64>)>);

impl Rims {
    pub fn read(file: &[u8]) -> Self {
        let mut all = HashMap::new();
        let mut left = file;
        // `#12=NAME('a text',#3,(#4,#5));`
        while let Some((entity, rest)) = entity(left) {
            left = rest;
            let Some(at) = entity.iter().position(|b| *b == b'=') else { continue };
            let Some(id) = number(entity[..at].trim_ascii()) else { continue };
            let is = entity[at + 1..].trim_ascii();
            let name = is.split(|b| *b == b'(').next().unwrap_or_default().trim_ascii();
            if WAY.contains(&name) {
                all.insert(id, (name == b"ORIENTED_EDGE", named(&is[name.len()..])));
            }
        }
        Self(all)
    }

    /// How many edges of this shell don't have a face on both sides. None if the file doesn't say.
    pub fn of(&self, shell: u64) -> Option<usize> {
        let mut uses: HashMap<u64, usize> = HashMap::new();
        let mut left = self.0.get(&shell)?.1.clone();
        while let Some(id) = left.pop() {
            match self.0.get(&id) {
                Some((true, to)) => to.iter().for_each(|edge| *uses.entry(*edge).or_default() += 1),
                Some((false, to)) => left.extend(to),
                None => {}
            }
        }
        Some(uses.values().filter(|n| *n % 2 == 1).count())
    }
}

/// Up to the next semicolon that isn't in a text, and what follows it.
fn entity(from: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut text = false;
    let end = from.iter().position(|b| {
        text ^= *b == b'\'';
        *b == b';' && !text
    })?;
    Some((&from[..end], &from[end + 1..]))
}

fn number(from: &[u8]) -> Option<u64> {
    std::str::from_utf8(from.strip_prefix(b"#")?).ok()?.parse().ok()
}

/// Every `#12` that isn't in a text.
fn named(from: &[u8]) -> Vec<u64> {
    let outside = from.split(|b| *b == b'\'').step_by(2);
    outside.flat_map(|t| t.split(|b| b"(), \t\r\n".contains(b))).filter_map(number).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_with_one_face_is_a_rim() {
        // Two faces that share the edges 31 and 32, and a third with one of its own.
        let file = "#1=CLOSED_SHELL('it''s; #99',(#2,#3));#2=ADVANCED_FACE('',(#4),#9,.T.);\n#3 = ADVANCED_FACE ( '', ( #5 ), #9, .F. ) ;#4=FACE_BOUND('',#6,.T.);#5=FACE_OUTER_BOUND('',#7,.T.);
            #6=EDGE_LOOP('',(#21,#22));#7=EDGE_LOOP('',(#23,#24));#21=ORIENTED_EDGE('',*,*,#31,.T.);#22=ORIENTED_EDGE('',*,*,#32,.T.);#23=ORIENTED_EDGE('',*,*,#31,.F.);#24=ORIENTED_EDGE('',*,*,#32,.F.);
            #8=OPEN_SHELL('',(#2,#3,#10));#10=ADVANCED_FACE('',(#11),#9,.T.);#11=FACE_BOUND('',#12,.T.);#12=EDGE_LOOP('',(#25));#25=ORIENTED_EDGE('',*,*,#33,.T.);";
        let rims = Rims::read(file.as_bytes());
        assert_eq!((rims.of(1), rims.of(8), rims.of(40)), (Some(0), Some(1), None));
        assert_eq!(Rims::read(b"#1=CLOSED_SHELL('',(#2").of(1), None);
    }
}
