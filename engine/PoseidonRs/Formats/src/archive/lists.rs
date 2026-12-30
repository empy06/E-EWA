//! Arrays, maps, objects and references.

use poseidon_core::{Keyed, StringMap};

use crate::paramfile::ClassId;

use super::cursor::{Archive, Mode, Pass};
use super::value::{save_array, Element, Vector3};
use super::{Error, Object, Reference, Result, Serialize};

fn item_name(index: usize) -> String {
    format!("Item{index}")
}

impl<C> Archive<'_, C> {
    /// `SerializeArray`: numbers or texts in one entry. An empty array is not written, and a
    /// missing one is empty. So is an entry that is not an array.
    pub fn array<T: Element>(
        &mut self,
        name: impl AsRef<[u8]>,
        values: &mut Vec<T>,
        min_version: i32,
    ) -> Result {
        if self.is_newer(min_version) {
            return Ok(());
        }
        let name = name.as_ref();
        match self.mode {
            Mode::Save if values.is_empty() => {}
            Mode::Save => save_array(&mut self.state.file.class_mut(self.class), name, values),
            Mode::Load(Pass::First) => {
                let entry = self.class_view().find(name);
                *values = entry.map_or_else(Vec::new, |e| e.items().map(T::load).collect());
            }
            Mode::Load(Pass::Second) => {}
        }
        Ok(())
    }

    /// `SerializeArray` of `Vector3`: a class with one entry for each vector. Unlike other
    /// arrays, it is written even if it is empty, and must be there.
    ///
    /// DIVERGENCE: if a vector is missing or damaged, those after it are uninitialised in C++.
    /// Here they are zero.
    pub fn vectors(
        &mut self,
        name: impl AsRef<[u8]>,
        values: &mut Vec<Vector3>,
        min_version: i32,
    ) -> Result {
        if self.is_newer(min_version) || self.is_second_pass() {
            return Ok(());
        }
        let class = self.require(name.as_ref())?;
        let mut list = self.at(class);
        list.count(values, min_version, Vector3::default)?;
        for (i, value) in values.iter_mut().enumerate() {
            list.value(format!("vector{i}"), value, min_version)?;
        }
        Ok(())
    }

    /// The entry `items` of a list: written, or read to resize `values`. As in C++, elements
    /// that exist already stay and are loaded over.
    fn count<T>(&mut self, values: &mut Vec<T>, min_version: i32, new: fn() -> T) -> Result {
        let mut count = values.len() as i32;
        self.value("items", &mut count, min_version)?;
        if self.is_first_pass() {
            self.resize(values, count, new)?;
        }
        Ok(())
    }

    fn resize<T>(&mut self, values: &mut Vec<T>, count: i32, new: fn() -> T) -> Result {
        let count = usize::try_from(count).unwrap_or(0);
        self.state.missing_items += count.saturating_sub(self.class_view().len());
        if self.state.has_too_many_items() {
            return Err(self.fail(Error::Structure, "items"));
        }
        values.resize_with(count, new);
        Ok(())
    }

    /// What all lists of classes have in common. `None` if there is nothing (more) to do.
    fn open_list<T>(
        &mut self,
        name: &[u8],
        values: &mut Vec<T>,
        min_version: i32,
        new: fn() -> T,
    ) -> Result<Option<ClassId>> {
        if self.is_newer(min_version) || self.is_saving() && values.is_empty() {
            return Ok(None);
        }
        let Some(class) = self.open(name) else {
            if self.is_first_pass() {
                values.clear();
            }
            // Something has to be there, or the second pass would not find the first one's items.
            return if values.is_empty() { Ok(None) } else { Err(self.fail(Error::NoEntry, name)) };
        };
        self.at(class).count(values, min_version, new)?;
        Ok(Some(class))
    }

    /// `Serialize` of an `AutoArray`: a list of classes. An empty list is not written, and a
    /// missing one is empty.
    ///
    /// **Errors in items are ignored**, as in C++, where a macro is missing in this function. An
    /// item that is missing or damaged keeps what it had, and loading or saving carries on with
    /// the next one. Only [`Self::error_context`] shows that something was wrong. The exception
    /// is [`MAX_MISSING_ITEMS`](super::MAX_MISSING_ITEMS).
    pub fn items<T: Serialize<C> + Default>(
        &mut self,
        name: impl AsRef<[u8]>,
        values: &mut Vec<T>,
        min_version: i32,
    ) -> Result {
        self.serialize_items(name.as_ref(), values, min_version, false)
    }

    /// `SerializeDef`: like [`Self::items`], but leaves out items for which
    /// [`Serialize::is_default`] is true. When loading, items that are missing get
    /// [`Serialize::load_default`].
    pub fn items_or_default<T: Serialize<C> + Default>(
        &mut self,
        name: impl AsRef<[u8]>,
        values: &mut Vec<T>,
        min_version: i32,
    ) -> Result {
        self.serialize_items(name.as_ref(), values, min_version, true)
    }

    fn serialize_items<T: Serialize<C> + Default>(
        &mut self,
        name: &[u8],
        values: &mut Vec<T>,
        min_version: i32,
        leave_out: bool,
    ) -> Result {
        let Some(class) = self.open_list(name, values, min_version, T::default)? else {
            return Ok(());
        };
        let outer = self.class;
        let mut list = self.at(class);
        for (i, item) in values.iter_mut().enumerate() {
            if leave_out && list.is_saving() && item.is_default(&list) {
                continue;
            }
            let name = item_name(i);
            if let Some(class) = list.open(name.as_bytes()) {
                let _ignored = item.serialize(&mut list.at(class));
                if list.state.has_too_many_items() {
                    return Err(Error::Structure);
                }
            } else if leave_out && list.is_loading() {
                item.load_default(&mut list);
            } else {
                // C++ puts the whole path of the list behind that of the class around it.
                let member =
                    [&list.class_view().context(None), &b"."[..], name.as_bytes()].concat();
                list.state.fail(outer, Error::NoEntry, &member);
            }
        }
        Ok(())
    }

    /// `Serialize` of a `MapStringToClass`: a list of classes in the order of the table. It is
    /// written even if it is empty, and must be there. Loading adds to what is in the map, and
    /// ends at the first error.
    ///
    /// The table can have another order than the file, so the second pass finds each item by its
    /// key. For that it loads a copy, as in the first pass.
    pub fn map<T: Serialize<C> + Keyed + Default>(
        &mut self,
        name: impl AsRef<[u8]>,
        map: &mut StringMap<T>,
        min_version: i32,
    ) -> Result {
        if self.is_newer(min_version) {
            return Ok(());
        }
        let name = name.as_ref();
        let class = self.require(name)?;
        let mut count = map.len() as i32;
        if self.is_saving() {
            self.at(class).value("items", &mut count, min_version)?;
            for (i, item) in map.iter_mut().enumerate() {
                self.map_item(name, class, i, item)?;
            }
            return Ok(());
        }
        let is_second = self.is_second_pass();
        let mut first = self.at(self.class);
        first.set_pass(Pass::First);
        first.at(class).value("items", &mut count, min_version)?;
        for i in 0..count {
            let mut item = T::default();
            first.map_item(name, class, i as usize, &mut item)?;
            if !is_second {
                map.insert(item);
            } else if let Some(item) = map.get_mut(item.key()) {
                let mut second = first.at(first.class);
                second.set_pass(Pass::Second);
                second.map_item(name, class, i as usize, item)?;
            }
        }
        Ok(())
    }

    fn map_item<T: Serialize<C>>(
        &mut self,
        list_name: &[u8],
        list: ClassId,
        index: usize,
        item: &mut T,
    ) -> Result {
        let name = item_name(index);
        let Some(class) = self.at(list).open(name.as_bytes()) else {
            let member = [list_name, b".", name.as_bytes()].concat();
            return Err(self.fail(Error::NoEntry, member));
        };
        item.serialize(&mut self.at(class))
    }

    /// `Serialize` of a `Ref` or `SRef`: an object that the archive owns, or nothing. Nothing is
    /// written for `None`. The first pass creates the object, and the second must find the class
    /// again.
    pub fn object<T: Object<C>>(
        &mut self,
        name: impl AsRef<[u8]>,
        value: &mut Option<T>,
        min_version: i32,
    ) -> Result {
        if self.is_newer(min_version) {
            return Ok(());
        }
        let name = name.as_ref();
        if self.is_first_pass() {
            *value = None;
            let Some(class) = self.open(name) else { return Ok(()) };
            let mut ar = self.at(class);
            *value = T::create(&mut ar);
            // The new object may have changed the pass of `ar`, but C++ also goes on with that.
            return value.as_mut().map_or(Ok(()), |object| object.serialize(&mut ar));
        }
        let Some(object) = value else { return Ok(()) };
        let class = self.require(name)?;
        object.serialize(&mut self.at(class))
    }

    /// `Serialize` of a `RefArray`, or of a `StaticArray` of `Ref`: a list of objects. An empty
    /// list is not written, and a missing one is empty. Places without an object are kept.
    /// Unlike in [`Self::items`], an error in one object ends it.
    pub fn objects<T: Object<C>>(
        &mut self,
        name: impl AsRef<[u8]>,
        values: &mut Vec<Option<T>>,
        min_version: i32,
    ) -> Result {
        let Some(class) = self.open_list(name.as_ref(), values, min_version, || None)? else {
            return Ok(());
        };
        let mut list = self.at(class);
        for (i, value) in values.iter_mut().enumerate() {
            list.object(item_name(i), value, min_version)?;
        }
        Ok(())
    }

    /// `SerializeRef`: a handle to an object that is stored elsewhere. Nothing is written for
    /// `None` or if the object is gone. Loading happens in the second pass only.
    pub fn reference<T: Reference<C>>(
        &mut self,
        name: impl AsRef<[u8]>,
        value: &mut Option<T>,
        min_version: i32,
    ) -> Result {
        if self.is_newer(min_version) || self.is_first_pass() {
            return Ok(());
        }
        let name = name.as_ref();
        if self.is_saving() {
            let context = &*self.context();
            let Some(value) = value.as_ref().filter(|value| value.exists(context)) else {
                return Ok(());
            };
            let class = self.require(name)?;
            return value.save(&mut self.at(class));
        }
        *value = self.open(name).and_then(|class| {
            let mut ar = self.at(class);
            ar.set_pass(Pass::First);
            T::load(&mut ar)
        });
        Ok(())
    }

    /// `SerializeRefs`: a list of handles. An empty list is not written, and a missing one is
    /// empty. Places without an object are kept.
    pub fn references<T: Reference<C>>(
        &mut self,
        name: impl AsRef<[u8]>,
        values: &mut Vec<Option<T>>,
        min_version: i32,
    ) -> Result {
        if self.is_newer(min_version)
            || self.is_first_pass()
            || self.is_saving() && values.is_empty()
        {
            return Ok(());
        }
        let name = name.as_ref();
        let Some(class) = self.open(name) else {
            if self.is_saving() {
                return Err(self.fail(Error::NoEntry, name));
            }
            values.clear();
            return Ok(());
        };
        let mut count = values.len() as i32;
        if self.is_saving() {
            self.at(class).value("items", &mut count, min_version)?;
        } else {
            let Some(items) = self.at(class).class_view().find("items").map(|e| e.int()) else {
                return Err(self.fail(Error::NoEntry, [name, b".items"].concat()));
            };
            self.at(class).resize(values, items, || None)?;
        }
        let mut list = self.at(class);
        for (i, value) in values.iter_mut().enumerate() {
            list.reference(item_name(i), value, min_version)?;
        }
        Ok(())
    }
}
