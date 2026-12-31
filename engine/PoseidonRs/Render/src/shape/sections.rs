//! Sections: faces in a row that have the same look, so that they are drawn at once. Named
//! selections of faces that something animates need sections of their own.

use std::cmp::Ordering;
use std::ops::Range;

use poseidon_core::sort::qsort;

use super::faces::{Face, Faces, FacesMut, NewFaces, Texture};
use super::order::compare_textures;
use super::special;
use crate::mesh::{at, material};

/// What the faces of a section have in common.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub texture: Texture,
    pub special: u32,
    pub material: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub look: Look,
    pub faces: Range<usize>,
}

/// The numbers of the faces of a named selection.
#[derive(Debug, PartialEq, Eq)]
pub struct Selection<'a> {
    pub faces: &'a mut [i16],
    pub needs_sections: bool,
}

/// Faces of one look, by number: `ShapeSectionWork`. The runs are in the order in which they were
/// found, and those next to each other stay apart: `AddInterval` would join them only if they were
/// before and behind each other.
#[derive(Clone, Debug, PartialEq)]
struct Group {
    look: Look,
    runs: Vec<Range<usize>>,
}

impl Group {
    /// `IntervalArray::Delete`. False if the face is not there.
    fn take(&mut self, face: usize) -> bool {
        let Some(index) = self.runs.iter().position(|run| run.contains(&face)) else {
            return false;
        };
        let run = &mut self.runs[index];
        if run.start == face {
            run.start += 1;
            if run.start == run.end {
                self.runs.remove(index);
            }
        } else {
            let end = std::mem::replace(&mut run.end, face);
            if face + 1 < end {
                self.runs.push(face + 1..end);
            }
        }
        true
    }

    /// Moves faces that are also in a selection to a new group.
    fn split(&mut self, selection: &[i16]) -> Self {
        let selected = selection.iter().filter_map(|&face| usize::try_from(face).ok());
        let runs = selected.filter(|&face| self.take(face)).map(|face| face..face + 1).collect();
        Self { look: self.look, runs }
    }
}

/// Everything about sections for which the faces need not be moved. `None` if they have to be:
/// C++ meant to accept several sections if each is in one piece, but takes the first look it finds
/// again for a different one, and the other way round.
fn single_section(faces: Faces, look: &impl Fn(&Face) -> Look) -> Option<Option<Section>> {
    let mut all = faces.iter();
    let Some(first) = all.next() else {
        return Some(None);
    };
    let first = look(&first);
    if all.any(|face| look(&face) != first) {
        return None;
    }
    Some(Some(Section { look: first, faces: 0..faces.len() }))
}

/// The faces of each look, in the order in which the looks appear.
fn group(faces: &[Face], look: &impl Fn(&Face) -> Look) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut last = 0;
    for (number, face) in faces.iter().enumerate() {
        let look = look(face);
        if groups.get(last).is_some_and(|group| group.look == look) {
            if let Some(run) = groups[last].runs.last_mut() {
                run.end = number + 1;
            }
            continue;
        }
        last = groups.iter().position(|group| group.look == look).unwrap_or(groups.len());
        if last == groups.len() {
            groups.push(Group { look, runs: Vec::new() });
        }
        groups[last].runs.push(number..number + 1);
    }
    groups
}

/// Splits groups until each is either inside of the selection or outside.
fn split_groups(groups: &mut Vec<Group>, selection: &[i16]) {
    for index in 0..groups.len() {
        let group = &mut groups[index];
        let split = group.split(selection);
        if group.runs.is_empty() {
            *group = split;
        } else if !split.runs.is_empty() {
            groups.push(split);
        }
    }
}

/// `CompareSecPoly`. Faces with ordered alpha come last and keep their order; textures of the
/// cockpits of tanks rely on it.
fn compare(groups: &[Group], a: &(usize, Range<usize>), b: &(usize, Range<usize>)) -> Ordering {
    let is_ordered = |look: &Look| look.special & special::ALPHA_ORDERED != 0;
    // Differences that do not fit into an int turn around, as in C++.
    let difference = |a: u32, b: u32| (a.wrapping_sub(b) as i32).cmp(&0);
    let (look_a, look_b) = (&groups[a.0].look, &groups[b.0].look);
    match (is_ordered(look_a), is_ordered(look_b)) {
        (true, true) => return a.1.start.cmp(&b.1.start),
        (ordered_a, ordered_b) if ordered_a != ordered_b => return ordered_a.cmp(&ordered_b),
        _ => {}
    }
    compare_textures(look_a.texture, look_b.texture)
        .then_with(|| difference(look_a.special, look_b.special))
        .then_with(|| difference(look_a.material as u32, look_b.material as u32))
        .then_with(|| a.0.cmp(&b.0))
}

/// What [`find_sections`] did.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub sections: Vec<Section>,
    /// Whether the faces and the selections were changed.
    pub reordered: bool,
}

/// `FindSections`: brings faces of the same look together and makes a section of each group. The
/// material comes from the `flags` of the vertices; without them it is 0.
pub fn find_sections(
    faces: &mut FacesMut,
    flags: Option<&[u32]>,
    selections: &mut [Selection],
) -> Found {
    let all = faces.as_faces();
    let look = |face: &Face| {
        let corners = |flags| face.corners.iter().map(move |&corner| at(flags, i32::from(corner)));
        let material = flags.map_or(0, |flags| material(corners(flags)));
        Look { texture: face.texture, special: face.special, material }
    };
    if !selections.iter().any(|selection| selection.needs_sections) {
        if let Some(section) = single_section(all, &look) {
            return Found { sections: section.into_iter().collect(), reordered: false };
        }
    }

    let list: Vec<_> = all.iter().collect();
    let mut groups = group(&list, &look);
    for selection in selections.iter().filter(|selection| selection.needs_sections) {
        split_groups(&mut groups, selection.faces);
    }
    let runs = |(index, group): (usize, &Group)| {
        group.runs.iter().map(move |run| (index, run.clone())).collect::<Vec<_>>()
    };
    let mut order: Vec<_> = groups.iter().enumerate().flat_map(runs).collect();
    qsort(&mut order, |a, b| compare(&groups, a, b));

    let mut new_numbers = vec![0; list.len()];
    for (new, old) in order.iter().flat_map(|(_, run)| run.clone()).enumerate() {
        // Faces have short numbers in selections of C++, too.
        new_numbers[old] = new as i16;
    }
    for face in selections.iter_mut().flat_map(|selection| selection.faces.iter_mut()) {
        // DIVERGENCE: C++ reads memory outside of the list for a face that does not exist.
        let new = usize::try_from(*face).ok().and_then(|face| new_numbers.get(face));
        *face = new.copied().unwrap_or(*face);
    }

    let mut sorted = NewFaces::with_capacity(all.len(), all.layout());
    let mut sections: Vec<Section> = Vec::new();
    let mut last = None;
    for (group, run) in order {
        let start = sorted.words().len();
        sorted.append(all.words(list[run.start].at.start..list[run.end - 1].at.end), run.len());
        let end = sorted.words().len();
        match sections.last_mut().filter(|_| last == Some(group)) {
            Some(section) => section.faces.end = end,
            None => sections.push(Section { look: groups[group].look, faces: start..end }),
        }
        last = Some(group);
    }
    faces.replace(&sorted);
    Found { sections, reordered: true }
}

/// The first part of `DefineSections`: a section for every row of faces with the same texture and
/// flags. The faces stay where they are.
pub fn rows(faces: Faces) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for face in faces.iter() {
        let look = Look { texture: face.texture, special: face.special, material: 0 };
        match sections.last_mut() {
            Some(section) if section.look == look => section.faces.end = face.at.end,
            _ => sections.push(Section { look, faces: face.at }),
        }
    }
    sections
}

/// The faces of a selection as ranges of the block. Only those that come one after the other in
/// the selection are joined.
fn runs(starts: &[usize], selection: &[i16]) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for &face in selection {
        // DIVERGENCE: C++ reads memory outside of the list for a face that does not exist.
        let face = usize::try_from(face).ok().and_then(|face| starts.get(face..=face + 1));
        let Some(&[start, end]) = face else {
            continue;
        };
        match runs.last_mut() {
            Some(run) if run.end == start => run.end = end,
            _ => runs.push(start..end),
        }
    }
    runs
}

/// `AddSection`: splits a section so that no part is only partly in a selection. The first part
/// is what is left of the section itself.
pub fn split_section<'a>(
    faces: Faces,
    section: Range<usize>,
    selections: impl Iterator<Item = &'a [i16]>,
) -> Vec<Range<usize>> {
    let starts: Vec<_> = faces.iter().map(|face| face.at.start).chain([faces.len()]).collect();
    let mut parts = vec![section];
    // Every run is a selection of its own.
    for run in selections.flat_map(|selection| runs(&starts, selection)) {
        for index in 0..parts.len() {
            let part = parts[index].clone();
            if part.start >= run.end || part.end <= run.start {
                continue;
            }
            if run.start > part.start {
                parts.push(part.start..run.start);
                parts[index].start = run.start;
            }
            if run.end < part.end {
                parts.push(run.end..part.end);
                parts[index].end = run.end;
            }
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::super::faces::tests::stream;
    use super::*;
    use crate::mesh::flags;

    /// The first corner of every face.
    fn names(faces: &NewFaces) -> Vec<i16> {
        faces.as_faces().iter().map(|face| face.corners[0]).collect()
    }

    fn sizes(found: &Found) -> Vec<usize> {
        found.sections.iter().map(|section| section.faces.len()).collect()
    }

    #[test]
    fn one_look() {
        let mut faces = stream([(5, 1, &[0]), (5, 1, &[1, 2])]);
        let found = find_sections(&mut faces.as_faces_mut(), None, &mut []);
        let look = Look { texture: 5, special: 1, material: 0 };
        let section = Section { look, faces: 0..faces.words().len() };
        assert_eq!(found, Found { sections: vec![section], reordered: false });
        let none = find_sections(&mut stream([]).as_faces_mut(), None, &mut []);
        assert_eq!(none, Found { sections: vec![], reordered: false });
    }

    #[test]
    fn sorted_by_look() {
        let ordered = special::ALPHA_ORDERED;
        let mut faces = stream([
            (1, ordered, &[0]),
            (9, 0, &[1]),
            (2, 0, &[2]),
            (3, ordered, &[3]),
            (9, 0, &[4]),
            (1, ordered, &[5]),
            (2, 0, &[6]),
        ]);
        let mut numbers = [0, 1, 6, 99];
        let mut selections = [Selection { faces: &mut numbers, needs_sections: false }];
        let vertices = [0, 0, flags::USER_STEP, 0, 0, 0, 0];
        let found = find_sections(&mut faces.as_faces_mut(), Some(&vertices), &mut selections);
        assert_eq!(names(&faces), [6, 2, 4, 1, 0, 3, 5]);
        assert_eq!(numbers, [4, 3, 0, 99]);
        let one = faces.words().len() / 7;
        assert_eq!(sizes(&found), [one, one, 2 * one, one, one, one]);
        assert_eq!(found.sections[1].look, Look { texture: 2, special: 0, material: 1 });
    }

    #[test]
    fn sections_for_selections() {
        let mut faces = stream([(1, 0, &[0]), (1, 0, &[1]), (1, 0, &[2]), (1, 0, &[3])]);
        let mut numbers = [2, 1, 1];
        let mut selections = [Selection { faces: &mut numbers, needs_sections: true }];
        let found = find_sections(&mut faces.as_faces_mut(), None, &mut selections);
        let mut sorted = names(&faces);
        assert_eq!(sizes(&found), [faces.words().len() / 2; 2]);
        // The group that was split off is behind the rest.
        sorted[..2].sort_unstable();
        sorted[2..].sort_unstable();
        assert_eq!(sorted, [0, 3, 1, 2]);
    }

    #[test]
    fn taking_faces() {
        let mut group = Group { look: Look::default(), runs: vec![0..5, 7..8] };
        assert!(group.take(2) && !group.take(2) && !group.take(6));
        assert_eq!(group.runs, [0..2, 7..8, 3..5]);
        assert!(group.take(7) && group.take(0) && group.take(4));
        assert_eq!(group.runs, [1..2, 3..4]);
    }

    #[test]
    fn splitting() {
        let faces = stream([(0, 0, &[]), (0, 0, &[]), (0, 0, &[]), (0, 0, &[]), (0, 0, &[])]);
        let size = faces.words().len() / 5;
        let split = |selections: &[&[i16]]| -> Vec<_> {
            let all = 0..faces.words().len();
            let parts = split_section(faces.as_faces(), all, selections.iter().copied());
            parts.into_iter().map(|part| part.start / size..part.end / size).collect()
        };
        assert_eq!((split(&[]).len(), &split(&[])[0]), (1, &(0..5)));
        assert_eq!(split(&[&[1, 2]]), [1..3, 0..1, 3..5]);
        assert_eq!(split(&[&[1, 3, -1, 9]]), [1..2, 0..1, 3..4, 2..3, 4..5]);
        assert_eq!(split(&[&[0, 1, 2, 3, 4], &[4]]), [4..5, 0..4]);
    }

    #[test]
    fn finds_rows() {
        let corners: &[i16] = &[0, 1, 2];
        let faces = stream([(1, 2, corners), (1, 2, corners), (1, 3, corners), (1, 2, corners)]);
        let size = faces.words().len() / 4;
        let rows = rows(faces.as_faces());
        let places: Vec<_> = rows.iter().map(|row| (row.look.special, row.faces.clone())).collect();
        assert_eq!(places, [(2, 0..2 * size), (3, 2 * size..3 * size), (2, 3 * size..4 * size)]);
        assert!(super::rows(stream([]).as_faces()).is_empty());
    }
}
