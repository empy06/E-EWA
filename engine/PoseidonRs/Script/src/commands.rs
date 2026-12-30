//! The commands scripts can use: `GameNular`, `GameFunction`, `GameOperator` and the tables of
//! `GameState` that hold them.

use poseidon_core::text::to_lower;
use poseidon_core::{Keyed, StringMap};

use crate::builtins;
use crate::evaluator::Evaluator;
use crate::host::Host;
use crate::text::Text;
use crate::types::Type;
use crate::value::Value;

/// A command without operands, such as `player`.
///
/// A command gets the evaluator to report errors, to use variables and to run more script
/// code, and the host to do its work. It returns [`Value::Null`] if it has no result.
pub type NularFn<H> = fn(&mut Evaluator<H>, &mut H) -> Value;
/// A command with one operand on its right, such as `getPos a`.
pub type FunctionFn<H> = fn(&mut Evaluator<H>, &mut H, &Value) -> Value;
/// A command with an operand on each side, such as `a setPos b`.
pub type OperatorFn<H> = fn(&mut Evaluator<H>, &mut H, &Value, &Value) -> Value;

/// `GamePriority`: operators with a higher priority are done first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(i32)]
pub enum Priority {
    Or = 1,
    And,
    Comparison,
    /// Most commands of the game.
    Function,
    /// `functionFirst`, for `else`.
    FunctionFirst,
    /// `soucet`
    Add,
    /// `soucin`
    Multiply,
    /// `mocnina`. Commands with one operand are between this and `Multiply`.
    Power = 9,
}

/// `unar`
pub(crate) const UNARY: i32 = 8;
/// `zavorky`: what each bracket around an operator adds to its priority.
pub(crate) const BRACKET: i32 = 10;

pub(crate) struct Nular<H> {
    key: Vec<u8>,
    name: &'static str,
    pub result: Type,
    pub run: NularFn<H>,
}

/// All functions of one name. The first whose operand type fits is used.
pub(crate) struct Functions<H> {
    pub key: Vec<u8>,
    name: &'static str,
    pub variants: Vec<Function<H>>,
}

pub(crate) struct Function<H> {
    pub result: Type,
    pub run: FunctionFn<H>,
    pub operand: Type,
}

/// All operators of one name.
pub(crate) struct Operators<H> {
    pub key: Vec<u8>,
    name: &'static str,
    pub priority: Priority,
    pub variants: Vec<Operator<H>>,
}

pub(crate) struct Operator<H> {
    pub result: Type,
    pub run: OperatorFn<H>,
    pub left: Type,
    pub right: Type,
}

impl<H> Functions<H> {
    /// `TypeErrorFunction`: the expected and the found type. `None` if the type is not to blame.
    pub fn mismatch(&self, operand: Type) -> Option<(Type, Type)> {
        let expected = self.variants.iter().fold(Type::NONE, |all, f| all | f.operand);
        (!expected.contains(operand)).then_some((expected, operand))
    }
}

impl<H> Operators<H> {
    /// `TypeErrorOperator`: the expected and the found type of the operand that is to blame.
    /// `None` if both would do, only not together.
    pub fn mismatch(&self, left: Type, right: Type) -> Option<(Type, Type)> {
        let lefts = self.variants.iter().fold(Type::NONE, |all, o| all | o.left);
        let rights = self.variants.iter().fold(Type::NONE, |all, o| all | o.right);
        if !lefts.contains(left) {
            Some((lefts, left))
        } else {
            (!rights.contains(right)).then_some((rights, right))
        }
    }
}

impl<H> Keyed for Nular<H> {
    fn key(&self) -> &[u8] {
        &self.key
    }
}

impl<H> Keyed for Functions<H> {
    fn key(&self) -> &[u8] {
        &self.key
    }
}

impl<H> Keyed for Operators<H> {
    fn key(&self) -> &[u8] {
        &self.key
    }
}

/// `GameTypeType`
struct TypeInfo {
    ty: Type,
    /// The name in error messages. `None`: ask the host.
    text: Option<Text>,
}

/// The types and commands that scripts can use. Build this once, then share it between all
/// [`Evaluator`]s.
///
/// The arguments are in the order of the C++ tables, so
/// `GameFunction(GameArray, "getPos", ObjGetPos, GameObject)` becomes
/// `commands.function(Type::ARRAY, "getPos", get_pos, OBJECT)`.
pub struct Commands<H> {
    types: Vec<TypeInfo>,
    nulars: StringMap<Nular<H>>,
    functions: StringMap<Functions<H>>,
    operators: StringMap<Operators<H>>,
}

impl<H: Host> Default for Commands<H> {
    fn default() -> Self {
        Self::new()
    }
}

impl<H: Host> Commands<H> {
    /// `GameState::Init`: the types and commands of the language itself.
    pub fn new() -> Self {
        let mut commands = Self {
            types: Vec::new(),
            nulars: StringMap::new(),
            functions: StringMap::new(),
            operators: StringMap::new(),
        };
        for ty in [
            Type::SCALAR,
            Type::BOOL,
            Type::ARRAY,
            Type::STRING,
            Type::NOTHING,
            Type::IF,
            Type::WHILE,
            Type::FOR,
            Type::FOR_FROM,
            Type::FOR_TO,
        ] {
            commands.types.push(TypeInfo { ty, text: None });
        }
        builtins::register(&mut commands);
        commands
    }

    /// `NewType`. `text`: its name in error messages, in the language of the player.
    pub fn add_type(&mut self, ty: Type, text: impl Into<Text>) {
        self.types.push(TypeInfo { ty, text: Some(text.into()) });
    }

    /// `NewNularOp`. Has no effect if the name is taken.
    pub fn nular(&mut self, result: Type, name: &'static str, run: NularFn<H>) {
        let key = to_lower(name.as_bytes());
        if self.nulars.get(&key).is_none() {
            self.nulars.insert(Nular { key, name, result, run });
        }
    }

    /// `NewFunction`. If the name is taken, the older function wins for operands that fit both.
    pub fn function(
        &mut self,
        result: Type,
        name: &'static str,
        run: FunctionFn<H>,
        operand: Type,
    ) {
        let key = to_lower(name.as_bytes());
        let new = Function { result, run, operand };
        if let Some(functions) = self.functions.get_mut(&key) {
            functions.variants.push(new);
        } else {
            self.functions.insert(Functions { key, name, variants: vec![new] });
        }
    }

    /// `NewOperator`. If the name is taken, the older operator wins for operands that fit both,
    /// and all of that name keep the priority of the first.
    pub fn operator(
        &mut self,
        result: Type,
        name: &'static str,
        priority: Priority,
        run: OperatorFn<H>,
        left: Type,
        right: Type,
    ) {
        let key = to_lower(name.as_bytes());
        let new = Operator { result, run, left, right };
        if let Some(operators) = self.operators.get_mut(&key) {
            operators.variants.push(new);
        } else {
            self.operators.insert(Operators { key, name, priority, variants: vec![new] });
        }
    }
}

impl<H> Commands<H> {
    /// `AppendNularOpList`: the names, for text editors.
    pub fn nular_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.nulars.iter().map(|nular| nular.name)
    }

    /// `AppendFunctionList`
    pub fn function_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.functions.iter().map(|functions| functions.name)
    }

    /// `AppendOperatorList`
    pub fn operator_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.operators.iter().map(|operators| operators.name)
    }

    pub(crate) fn find_nular(&self, key: &[u8]) -> Option<&Nular<H>> {
        self.nulars.get(key)
    }

    pub(crate) fn find_function(&self, key: &[u8]) -> Option<&Functions<H>> {
        self.functions.get(key)
    }

    pub(crate) fn find_operator(&self, key: &[u8]) -> Option<&Operators<H>> {
        self.operators.get(key)
    }
}

impl<H: Host> Commands<H> {
    /// `GetTypeName`: the types in `ty`, in the language of the player.
    pub fn type_text(&self, mut ty: Type, host: &H) -> Vec<u8> {
        if ty == Type::VOID || ty == Type::ANY {
            return host.type_text(Type::VOID).into_owned();
        }
        if ty == Type::NOTHING {
            return host.type_text(Type::NOTHING).into_owned();
        }
        let mut names = Vec::new();
        if ty.contains(Type::VOID) {
            // C++ checks for GameAny first, but then does the same as for GameVoid.
            let all = if ty.contains(Type::ANY) { Type::ANY } else { Type::VOID };
            names.push(host.type_text(Type::VOID));
            ty = ty.without(all);
        }
        for info in &self.types {
            if ty.overlaps(info.ty) {
                names.push(match &info.text {
                    Some(text) => (&**text).into(),
                    None => host.type_text(info.ty),
                });
            }
        }
        names.retain(|name| !name.is_empty());
        names.join(&b","[..])
    }
}
