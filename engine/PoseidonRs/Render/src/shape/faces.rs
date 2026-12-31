//! The faces of a shape as `FaceArray` keeps them: one after the other in one block, each a `Poly`
//! that ends with its last corner. The block is borrowed from C++ and never copied to be read.

use std::ops::Range;

/// Where a texture ends and the flags of the face begin.
const SPECIAL: usize = size_of::<usize>() / 2;

/// The parts of a face that do not depend on its corners, in units of 16 bits, which is what faces
/// are aligned to. Compilers disagree about the padding before the number of corners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// From the start of a face to its first corner. The number of corners is right before it.
    pub corners: usize,
    /// The size of a face without its corners.
    pub size: usize,
}

impl Layout {
    /// The layout of the compilers for Linux.
    pub const ITANIUM: Self = Self { corners: SPECIAL + 3, size: SPECIAL + 5 };

    /// Where a face at the start of `words` has its corners and where it ends. `None` if there is
    /// no whole face.
    fn face(self, words: &[i16]) -> Option<(Range<usize>, usize)> {
        let count = usize::try_from(*words.get(self.corners.checked_sub(1)?)?).unwrap_or(0);
        let corners = self.corners..self.corners.checked_add(count)?;
        let end = self.size.max(self.corners) + count;
        // DIVERGENCE: C++ reads past the end of a stream that is cut off.
        (self.corners > SPECIAL + 2 && end <= words.len()).then_some((corners, end))
    }
}

/// Textures are only compared, and asked for something by C++; 0 is no texture.
pub type Texture = usize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face<'a> {
    /// The place of the face and that of the next one.
    pub at: Range<usize>,
    pub texture: Texture,
    pub special: u32,
    pub corners: &'a [i16],
}

fn get<const N: usize>(words: &[i16], start: usize) -> [i16; N] {
    std::array::from_fn(|i| words[start + i])
}

fn texture(words: &[i16]) -> Texture {
    let words: [i16; SPECIAL] = get(words, 0);
    let mut bytes = [0; size_of::<usize>()];
    for (to, word) in bytes.chunks_exact_mut(2).zip(words) {
        to.copy_from_slice(&word.to_ne_bytes());
    }
    usize::from_ne_bytes(bytes)
}

fn set_texture(words: &mut [i16], texture: Texture) {
    for (to, bytes) in words.iter_mut().zip(texture.to_ne_bytes().chunks_exact(2)) {
        *to = i16::from_ne_bytes([bytes[0], bytes[1]]);
    }
}

fn special(words: &[i16]) -> u32 {
    let [a, b] = get(words, SPECIAL).map(i16::to_ne_bytes);
    u32::from_ne_bytes([a[0], a[1], b[0], b[1]])
}

fn set_special(words: &mut [i16], special: u32) {
    let [a, b, c, d] = special.to_ne_bytes();
    words[SPECIAL] = i16::from_ne_bytes([a, b]);
    words[SPECIAL + 1] = i16::from_ne_bytes([c, d]);
}

#[derive(Clone, Copy, Debug)]
pub struct Faces<'a> {
    words: &'a [i16],
    layout: Layout,
}

impl<'a> Faces<'a> {
    pub fn new(words: &'a [i16], layout: Layout) -> Self {
        Self { words, layout }
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = Face<'a>> + Clone {
        self.range(0..self.words.len())
    }

    /// The faces that start in `range`, where the first one has to be at the start.
    pub fn range(&self, range: Range<usize>) -> impl Iterator<Item = Face<'a>> + Clone {
        let Self { words, layout } = *self;
        let mut start = range.start;
        std::iter::from_fn(move || {
            if start >= range.end {
                return None;
            }
            let words = words.get(start..)?;
            let (corners, end) = layout.face(words)?;
            let at = start..start + end;
            start = at.end;
            let corners = &words[corners];
            Some(Face { at, texture: texture(words), special: special(words), corners })
        })
    }

    pub(super) fn words(&self, range: Range<usize>) -> &'a [i16] {
        self.words.get(range).unwrap_or_default()
    }
}

/// A face that can be changed, except that it keeps its number of corners.
pub struct FaceMut<'a> {
    words: &'a mut [i16],
    corners: Range<usize>,
}

impl FaceMut<'_> {
    pub fn special(&self) -> u32 {
        special(self.words)
    }

    pub fn set_special(&mut self, flags: u32) {
        set_special(self.words, flags);
    }

    pub fn texture(&self) -> Texture {
        texture(self.words)
    }

    pub fn set_texture(&mut self, texture: Texture) {
        set_texture(self.words, texture);
    }

    pub fn corners(&self) -> &[i16] {
        &self.words[self.corners.clone()]
    }

    pub fn corners_mut(&mut self) -> &mut [i16] {
        &mut self.words[self.corners.clone()]
    }
}

pub struct FacesMut<'a> {
    words: &'a mut [i16],
    layout: Layout,
}

impl<'a> FacesMut<'a> {
    pub fn new(words: &'a mut [i16], layout: Layout) -> Self {
        Self { words, layout }
    }

    pub fn as_faces(&self) -> Faces<'_> {
        Faces { words: self.words, layout: self.layout }
    }

    pub fn for_each(&mut self, mut change: impl FnMut(FaceMut)) {
        let mut rest = &mut *self.words;
        while let Some((corners, end)) = self.layout.face(rest) {
            let (words, after) = rest.split_at_mut(end);
            change(FaceMut { words, corners });
            rest = after;
        }
    }

    /// Replaces all faces by as many words.
    pub(super) fn replace(&mut self, new: &NewFaces) {
        self.words.iter_mut().zip(&new.words).for_each(|(to, word)| *to = *word);
    }
}

/// A block of faces to be handed to C++.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewFaces {
    words: Vec<i16>,
    count: usize,
    layout: Layout,
}

impl NewFaces {
    pub fn with_capacity(words: usize, layout: Layout) -> Self {
        Self { words: Vec::with_capacity(words), count: 0, layout }
    }

    pub fn push(&mut self, texture: Texture, special: u32, corners: impl Iterator<Item = i16>) {
        let start = self.words.len();
        self.words.resize(start + self.layout.corners, 0);
        self.words.extend(corners);
        let count = self.words.len() - start - self.layout.corners;
        self.words.resize(start + self.layout.size.max(self.layout.corners) + count, 0);
        let words = &mut self.words[start..];
        set_texture(words, texture);
        set_special(words, special);
        words[self.layout.corners - 1] = count as i16;
        self.count += 1;
    }

    /// Appends `count` faces as they are.
    pub(super) fn append(&mut self, faces: &[i16], count: usize) {
        self.words.extend_from_slice(faces);
        self.count += count;
    }

    pub fn words(&self) -> &[i16] {
        &self.words
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn as_faces(&self) -> Faces<'_> {
        Faces { words: &self.words, layout: self.layout }
    }

    pub fn as_faces_mut(&mut self) -> FacesMut<'_> {
        FacesMut { words: &mut self.words, layout: self.layout }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn stream<const N: usize>(faces: [(Texture, u32, &[i16]); N]) -> NewFaces {
        let mut new = NewFaces::with_capacity(0, Layout::ITANIUM);
        for (texture, special, corners) in faces {
            new.push(texture, special, corners.iter().copied());
        }
        new
    }

    #[test]
    fn reads_what_it_writes() {
        for layout in [Layout::ITANIUM, Layout { corners: SPECIAL + 5, size: SPECIAL + 5 }] {
            let mut new = NewFaces::with_capacity(0, layout);
            new.push(0x1234_5678_9abc, 0x8765_4321, [1, 2, 3].into_iter());
            new.push(0, 5, [].into_iter());
            new.push(7, 0, [-1, 300].into_iter());
            assert_eq!(new.count(), 3);
            let faces: Vec<_> = new.as_faces().iter().collect();
            assert_eq!(faces.len(), 3);
            assert_eq!((faces[0].texture, faces[0].special), (0x1234_5678_9abc, 0x8765_4321));
            assert_eq!(faces[0].corners, [1, 2, 3]);
            assert_eq!((faces[1].special, faces[1].corners), (5, &[][..]));
            assert_eq!((faces[2].texture, faces[2].corners), (7, &[-1, 300][..]));
            assert_eq!(faces[1].at, faces[0].at.end..faces[2].at.start);
            let last = new.as_faces().range(faces[2].at.clone()).collect::<Vec<_>>();
            assert_eq!(last, faces[2..]);
        }
    }

    #[test]
    fn changes() {
        let mut new = stream([(1, 2, &[3, 4, 5]), (6, 7, &[8])]);
        new.as_faces_mut().for_each(|mut face| {
            face.set_special(face.special() | 0x100);
            face.set_texture(face.texture() + 1);
            face.corners_mut().iter_mut().for_each(|corner| *corner += 1);
        });
        assert_eq!(new, stream([(2, 0x102, &[4, 5, 6]), (7, 0x107, &[9])]));
    }

    #[test]
    fn damaged() {
        let new = stream([(1, 2, &[3, 4, 5]), (6, 7, &[8, 9, 10])]);
        for cut in 0..new.words().len() {
            let count = Faces::new(&new.words()[..cut], Layout::ITANIUM).iter().count();
            assert_eq!(count, cut / (new.words().len() / 2));
        }
        let mut words = new.words().to_vec();
        words[Layout::ITANIUM.corners - 1] = i16::MIN;
        // Such a face has no corners.
        Faces::new(&words, Layout::ITANIUM).iter().for_each(drop);
        let broken = Layout { corners: 0, size: 0 };
        assert_eq!(Faces::new(&words, broken).iter().count(), 0);
        assert_eq!(new.as_faces().range(4000..5000).count(), 0);
    }
}
