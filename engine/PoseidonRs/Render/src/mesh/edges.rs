//! Which faces of a body meet at each edge: `Edges.cpp`.

/// `MaxFacesPerVertex` counts 8, but there is room for 16.
const MAX_FACES_PER_POINT: usize = 16;

/// The faces of a shape, or their neighbours: the numbers of all faces in a row.
#[derive(Clone, Copy)]
pub struct Faces<'a> {
    /// Where the numbers of each face end.
    pub ends: &'a [i32],
    pub numbers: &'a [i16],
}

impl<'a> Faces<'a> {
    fn get(self, face: usize) -> &'a [i16] {
        let end = |face: usize| self.ends.get(face).and_then(|&end| usize::try_from(end).ok());
        let start = face.checked_sub(1).map_or(Some(0), end);
        start.zip(end(face)).and_then(|(start, end)| self.numbers.get(start..end)).unwrap_or(&[])
    }

    fn iter(self) -> impl Iterator<Item = &'a [i16]> {
        (0..self.ends.len()).map(move |face| self.get(face))
    }
}

/// The face on the other side of each edge.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Neighbours {
    /// For every corner, in the order of the faces, the face across the edge that ends there, or
    /// -1.
    pub faces: Vec<i16>,
    /// How often a face did not fit into the list of a point.
    pub too_complex: u32,
}

/// `FaceEdges::Build`: `faces` has the points of each corner, and `point_count` is how many there
/// are.
pub fn neighbours(faces: Faces, point_count: usize) -> Neighbours {
    let mut at_point: Vec<Vec<i16>> = vec![Vec::new(); point_count];
    let mut too_complex = 0;
    for (number, face) in faces.iter().enumerate() {
        for &point in face {
            // DIVERGENCE: C++ uses memory outside of the list for a point that does not exist.
            // Here it has no faces.
            let Some(list) = usize::try_from(point).ok().and_then(|i| at_point.get_mut(i)) else {
                continue;
            };
            if list.len() < MAX_FACES_PER_POINT {
                // Numbers of faces are short in C++, too.
                list.push(number as i16);
            } else {
                too_complex += 1;
            }
        }
    }
    let faces_at = |point: i16| {
        usize::try_from(point).ok().and_then(|i| at_point.get(i)).map_or(&[][..], Vec::as_slice)
    };
    let across = |face: usize, a: i16, b: i16| {
        let both = faces_at(a).iter().filter(|face| faces_at(b).contains(face));
        both.copied().find(|&other| usize::try_from(other) != Ok(face)).unwrap_or(-1)
    };
    let mut result = Vec::with_capacity(faces.numbers.len());
    for (number, face) in faces.iter().enumerate() {
        let before = face.last().into_iter().chain(face);
        result.extend(before.zip(face).map(|(&a, &b)| across(number, a, b)));
    }
    Neighbours { faces: result, too_complex }
}

/// `ComponentEdges::Build`: the same for one part of a shape. `component` has its faces and
/// `neighbours` what [`neighbours`] found for them; the result has the positions of these in
/// `component`, or -1 for faces of other parts.
pub fn component_neighbours(neighbours: &[i16], component: &[i16]) -> Vec<i16> {
    let position = |face| component.iter().position(|&own| own == face);
    // Positions are short in C++, too.
    neighbours.iter().map(|&face| position(face).map_or(-1, |position| position as i16)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tetrahedron and a triangle next to it.
    const FACES: Faces =
        Faces { ends: &[3, 6, 9, 12, 15], numbers: &[0, 1, 2, 0, 3, 1, 1, 3, 2, 2, 3, 0, 0, 1, 4] };

    #[test]
    fn tetrahedron() {
        let Neighbours { faces, too_complex } = neighbours(FACES, 5);
        assert_eq!(faces, [3, 1, 2, 0, 3, 2, 0, 1, 3, 0, 2, 1, -1, 0, -1]);
        assert_eq!(too_complex, 0);
        assert_eq!(component_neighbours(&faces[..6], &[1, 0]), [-1, 0, -1, 1, -1, -1]);
    }

    #[test]
    fn missing_points() {
        let Neighbours { faces, too_complex } = neighbours(FACES, 0);
        assert_eq!((faces, too_complex), (vec![-1; 15], 0));
        let broken = Faces { ends: &[3, 99, -1], numbers: &[0, 1, 2] };
        assert_eq!(neighbours(broken, 3).faces, [-1; 3]);
    }

    #[test]
    fn many_faces() {
        let ends: Vec<_> = (1..=20).map(|face| 3 * face).collect();
        let numbers = [0, 1, 2].repeat(20);
        let Neighbours { faces, too_complex } =
            neighbours(Faces { ends: &ends, numbers: &numbers }, 3);
        assert_eq!((faces[0], faces[3], faces[57]), (1, 0, 0));
        assert_eq!(too_complex, 12);
    }
}
