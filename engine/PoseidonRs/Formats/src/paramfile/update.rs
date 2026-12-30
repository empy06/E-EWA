//! Merging one config into another (`ParamClass::Update`).

use super::tree::{AccessMode, Class, ClassMut, Node};
use super::value::Value;
use super::Messages;

impl ClassMut<'_> {
    /// `Update`: add the entries of `source`, a class of another file, and overwrite those that
    /// exist here. Nothing is ever removed.
    ///
    /// * Values keep the type they have here; see [`ValueMut::set_text`](super::ValueMut).
    ///   Arrays are replaced as a whole.
    /// * Base classes are taken from `source`: a class without a base there loses the one it has
    ///   here. The base is looked up by name after the class itself has been added, so a new class
    ///   that inherits from an outer class of the same name becomes **its own base**. That is a bug
    ///   in C++, where looking for a missing entry in such a class crashes. Here it finds nothing,
    ///   but the inherited entries are missing all the same.
    /// * An unknown base, or a class or array on one side where the other has something else, ends
    ///   the merge of the class that contains it. The classes around it carry on.
    /// * An `access` entry that is merged in does not change the access mode.
    /// * Text values that are new do not work as expressions until
    ///   [`ParamFile::bind`](super::ParamFile::bind).
    ///
    /// The access mode of each class here decides about its own entries. A read-only class does
    /// not change. An add-only class gets new classes and arrays, but no new values, and what is
    /// there stays.
    ///
    /// DIVERGENCE: in C++ both files share the elements of merged arrays, so that setting an
    /// element in one also changes the other, and expressions in them use the variables of
    /// `source`, even after it is gone. Here they are copied.
    pub fn update(&mut self, source: Class<'_>) -> Messages {
        let mut messages = Messages::new();
        self.merge(source, &mut messages);
        messages
    }

    fn merge(&mut self, source: Class<'_>, messages: &mut Messages) {
        let id = self.id;
        let access = self.as_ref().access();
        if access >= AccessMode::READ_ONLY {
            return;
        }
        let add_only = access >= AccessMode::ADD_ONLY;
        for entry in source.entries() {
            let name = entry.name();
            let old = self.file.index_of(id, name);
            let Some(value) = entry.as_value() else {
                let class = entry.as_class().expect("neither value nor class");
                if !self.merge_class(class, old, messages) {
                    return;
                }
                continue;
            };
            let new = value.value();
            if let Value::Array(items) = new {
                let Some(old) = old else {
                    self.push(name, new.clone());
                    continue;
                };
                match &mut self.file.node_mut(id).entries[old] {
                    // Skipped, while the rest of the class is still merged.
                    Node::Value { value: Value::Array(_), .. } if add_only => {}
                    Node::Value { value: Value::Array(old), .. } => old.clone_from(items),
                    _ => return,
                }
            } else if !add_only {
                let Some(old) = old else {
                    let new = match new {
                        Value::Text(text) => Value::text(text.as_bytes()),
                        number => number.clone(),
                    };
                    self.push(name, new);
                    continue;
                };
                if let Node::Value { value: old, .. } = &mut self.file.node_mut(id).entries[old] {
                    match new {
                        Value::Text(text) => old.set_text(text.as_bytes()),
                        Value::Float(value) => old.set_float(*value),
                        Value::Int(value) => old.set_int(*value),
                        Value::Array(_) => {}
                    }
                }
            }
        }
    }

    /// False if the merge of this class has to stop.
    fn merge_class(
        &mut self,
        source: Class<'_>,
        old: Option<usize>,
        messages: &mut Messages,
    ) -> bool {
        let class = match old {
            Some(old) => match self.file.class_at((self.id, old)) {
                Some(class) => class,
                None => return false,
            },
            None => {
                let class = self.file.new_class(source.name(), Some(self.id));
                self.file.node_mut(class).owner = source.owner().to_vec();
                self.file.node_mut(self.id).entries.push(Node::Class(class));
                class
            }
        };
        let base = match source.base() {
            Some(base) => {
                let at = self.file.find(self.id, base.name(), true, true, None);
                let Some(base_here) = at.and_then(|at| self.file.class_at(at)) else {
                    messages.push(format!(
                        "{}: base class '{}' is not defined",
                        String::from_utf8_lossy(&self.as_ref().context(None)),
                        String::from_utf8_lossy(base.name())
                    ));
                    return false;
                };
                Some(base_here)
            }
            None => None,
        };
        let node = self.file.node_mut(class);
        if node.access < AccessMode::READ_ONLY {
            node.base = base;
        }
        self.file.class_mut(class).merge(source, messages);
        true
    }
}
