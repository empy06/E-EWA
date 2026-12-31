//! Which textures were used when, to find those that can go: `HMipCacheGL33` and
//! `GL33MipCacheRoot`.

use super::TextureId;

/// How a texture was used last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Used {
    ThisFrame,
    /// Loaded, but less detailed than wanted.
    ThisFramePartly,
    LastFrame,
    LastFramePartly,
    Before,
}

impl Used {
    const COUNT: usize = 5;
}

/// The five lists. A texture is in one of them or in none. The last one of a list was used the
/// longest time ago.
pub(super) struct Lists {
    /// Rings. The first ones are where the lists start and end, the others are the textures.
    links: Vec<Link>,
}

/// Places in `Lists::links`.
#[derive(Clone, Copy)]
struct Link {
    before: usize,
    after: usize,
}

impl Default for Lists {
    fn default() -> Self {
        Self { links: (0..Used::COUNT).map(Link::alone).collect() }
    }
}

impl Link {
    fn alone(at: usize) -> Self {
        Self { before: at, after: at }
    }
}

impl Lists {
    fn join(&mut self, before: usize, after: usize) {
        self.links[before].after = after;
        self.links[after].before = before;
    }

    pub fn remove(&mut self, texture: TextureId) {
        let at = Used::COUNT + texture;
        if let Some(&link) = self.links.get(at) {
            self.join(link.before, link.after);
            self.links[at] = Link::alone(at);
        }
    }

    /// Makes it the first one of `list`, wherever it was before.
    pub fn put(&mut self, list: Used, texture: TextureId) {
        let at = Used::COUNT + texture;
        self.links.extend((self.links.len()..=at).map(Link::alone));
        self.remove(texture);
        self.join(at, self.links[list as usize].after);
        self.join(list as usize, at);
    }

    /// Puts all of `from` in front of what is in `to`.
    pub fn move_all(&mut self, from: Used, to: Used) {
        let (from, to) = (from as usize, to as usize);
        let Link { before: last, after: first } = self.links[from];
        if first == from {
            return;
        }
        self.join(last, self.links[to].after);
        self.join(to, first);
        self.links[from] = Link::alone(from);
    }

    fn texture(at: usize) -> Option<TextureId> {
        at.checked_sub(Used::COUNT)
    }

    pub fn last(&self, list: Used) -> Option<TextureId> {
        Self::texture(self.links[list as usize].before)
    }

    /// The one in front of `texture`.
    pub fn before(&self, texture: TextureId) -> Option<TextureId> {
        Self::texture(self.links[Used::COUNT + texture].before)
    }

    /// From the last one to the first.
    pub fn iter(&self, list: Used) -> impl Iterator<Item = TextureId> + '_ {
        std::iter::successors(self.last(list), |&texture| self.before(texture))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order() {
        let mut lists = Lists::default();
        let all = |lists: &Lists, list| lists.iter(list).collect::<Vec<_>>();
        lists.remove(4);
        for texture in [3, 0, 7] {
            lists.put(Used::ThisFrame, texture);
        }
        assert_eq!(all(&lists, Used::ThisFrame), [3, 0, 7]);
        lists.put(Used::ThisFrame, 3);
        assert_eq!(all(&lists, Used::ThisFrame), [0, 7, 3]);
        lists.put(Used::Before, 7);
        lists.put(Used::Before, 5);
        lists.move_all(Used::ThisFrame, Used::Before);
        assert_eq!(all(&lists, Used::Before), [7, 5, 0, 3]);
        assert_eq!(all(&lists, Used::ThisFrame), []);
        lists.move_all(Used::ThisFrame, Used::Before);
        lists.move_all(Used::Before, Used::LastFrame);
        lists.remove(5);
        lists.remove(5);
        assert_eq!(all(&lists, Used::LastFrame), [7, 0, 3]);
        assert_eq!((lists.last(Used::Before), lists.before(3)), (None, None));
    }
}
