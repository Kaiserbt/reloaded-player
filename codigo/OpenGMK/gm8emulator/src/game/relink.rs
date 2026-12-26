//! Reloaded Player: loading a quick save state made with another version of the mod.
//!
//! A state holds everything in memory, the compiled code included, so loading it as it is would bring
//! back the old mod. Here the moment is kept (room, instances, variables, lists, pictures...) and the
//! code is the one of the game that is open.
//!
//! Compiled code and variables name things by number, and the numbers depend on the code that was
//! compiled. The compiler in use stays, and what comes from the state gets its numbers.
//!
//! The game rewrites the events of some objects and the code of some rooms while it starts. For those
//! the open game's version wins, as it has already done it with the new code. What only the state
//! changed (or only it has) is kept.
//!
//! Nothing of the open game changes until the state is ready.

use crate::{
    action::Tree,
    asset::{Object, Room},
    game::{Assets, Game, SaveState},
    gml::{
        self,
        runtime::{ArrayAccessor, FieldAccessor, InstanceIdentifier, Instruction, Node, VariableAccessor},
        Compiler,
    },
    instance::Field,
};
use serde::Serialize;
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    rc::Rc,
};

/// Fingerprint (FNV-1a) of some data. It tells versions apart; it is not meant against forgery.
pub fn fingerprint(seed: u64, data: &[u8]) -> u64 {
    data.iter().fold(seed ^ 0xCBF2_9CE4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01B3))
}

fn mark_of(value: &impl Serialize) -> u64 {
    fingerprint(0, &bincode::serialize(value).unwrap_or_default())
}

/// A piece of code that belongs to an object or a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    Event(usize, usize, u32),
    Room(usize),
}

impl Place {
    pub fn to_text(self) -> String {
        match self {
            Self::Event(object, kind, number) => format!("o{object}.{kind}.{number}"),
            Self::Room(room) => format!("s{room}"),
        }
    }

    pub fn from_text(text: &str) -> Option<Self> {
        if let Some(room) = text.strip_prefix('s') {
            return room.parse().ok().map(Self::Room)
        }
        let mut parts = text.strip_prefix('o')?.split('.');
        let place = Self::Event(parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        parts.next().is_none().then_some(place)
    }
}

fn places(assets: &Assets) -> impl Iterator<Item = (Place, u64)> + '_ {
    let objects = assets.objects.iter().enumerate().filter_map(|(i, o)| Some((i, o.as_ref()?)));
    let events = objects.flat_map(|(i, o)| {
        let kinds = o.events.iter().enumerate();
        kinds.flat_map(move |(kind, map)| map.iter().map(move |(n, tree)| (Place::Event(i, kind, *n), mark_of(tree))))
    });
    let rooms = assets.rooms.iter().enumerate().filter_map(|(i, r)| Some((Place::Room(i), room_mark(r.as_ref()?))));
    events.chain(rooms)
}

fn room_mark(room: &Room) -> u64 {
    mark_of(&(&room.creation_code, &room.instances))
}

/// The game as it was in its file, before running: to know what changed since.
pub struct Original {
    code: HashMap<Place, u64>,
    names: Names,
}

/// Names of the assets of each kind, with the picture each one has in the game's file (-1 = none).
struct Names([Vec<Option<(gml::String, i32)>>; 7]);

impl Names {
    fn of(assets: &Assets) -> Self {
        fn list<T>(assets: &[Option<Box<T>>], get: impl Fn(&T) -> (&gml::String, i32)) -> Vec<Option<(gml::String, i32)>> {
            assets.iter().map(|a| a.as_ref().map(|a| get(a)).map(|(n, p)| (n.clone(), p))).collect()
        }
        Self([
            list(&assets.objects, |a| (&a.name, -1)),
            list(&assets.rooms, |a| (&a.name, -1)),
            list(&assets.sounds, |a| (&a.name, -1)),
            list(&assets.paths, |a| (&a.name, -1)),
            list(&assets.sprites, |a| (&a.name, a.frames.first().map_or(-1, |f| f.atlas_ref.0))),
            list(&assets.backgrounds, |a| (&a.name, a.atlas_ref.map_or(-1, |r| r.0))),
            list(&assets.fonts, |a| (&a.name, a.chars.first().map_or(-1, |c| c.atlas_ref.0))),
        ])
    }

    /// Whether `state` has the same assets in the same places. It may have more after them (the game
    /// adds them while running), and pictures replaced by new ones, which start at number `stock`.
    fn fits(&self, state: &Self, stock: i32) -> bool {
        self.0.iter().zip(&state.0).all(|(ours, theirs)| {
            ours.len() <= theirs.len()
                && ours.iter().zip(theirs).all(|pair| match pair {
                    (Some((name, picture)), Some((old_name, old_picture))) => {
                        *old_picture >= stock || (name == old_name && picture == old_picture)
                    },
                    (_, None) => true,
                    (None, Some((_, old_picture))) => *old_picture >= stock,
                })
        })
    }
}

impl Original {
    pub fn of(assets: &Assets) -> Self {
        Self { code: places(assets).collect(), names: Names::of(assets) }
    }

    /// Code that the game has changed, added or removed since it started.
    pub fn changes(&self, assets: &Assets) -> BTreeSet<Place> {
        let now: HashMap<Place, u64> = places(assets).collect();
        let gone = self.code.keys().filter(|p| !now.contains_key(p)).copied();
        now.iter().filter(|(p, mark)| self.code.get(p) != Some(mark)).map(|(p, _)| *p).chain(gone).collect()
    }
}

/// Changes the numbers in compiled code from those of one compiler to those of another.
struct Links {
    fields: Vec<usize>,
    scripts: HashMap<usize, Result<usize, String>>,
    constants: HashMap<usize, usize>,
    extensions: HashMap<usize, usize>,
    /// The code names something that doesn't exist: the state is damaged.
    broken: bool,
}

type NumberTable = HashMap<Box<[u8]>, usize>;

fn match_names(from: &NumberTable, to: &NumberTable) -> HashMap<usize, usize> {
    from.iter().filter_map(|(name, id)| Some((*id, *to.get(name)?))).collect()
}

impl Links {
    /// `scripts`: the names of the state's scripts, in order.
    fn new(from: &Compiler, to: &mut Compiler, scripts: &[Option<gml::String>]) -> Self {
        let scripts = scripts.iter().enumerate().filter_map(|(i, s)| Some((i, s.as_ref()?)));
        Self {
            scripts: scripts.map(|(i, s)| (i, to.get_script_id(s.as_ref()).ok_or_else(|| s.to_string()))).collect(),
            fields: to.merge_fields(from.field_names()),
            constants: match_names(from.user_constants(), to.user_constants()),
            extensions: match_names(from.extension_functions(), to.extension_functions()),
            broken: false,
        }
    }

    fn field(&mut self, id: &mut usize) {
        match self.fields.get(*id) {
            Some(new) => *id = *new,
            None => self.broken = true,
        }
    }

    fn variables(&mut self, fields: &mut HashMap<usize, Field>) {
        *fields = std::mem::take(fields)
            .into_iter()
            .map(|(mut id, value)| {
                self.field(&mut id);
                (id, value)
            })
            .collect();
    }

    fn code(&mut self, code: &mut Rc<[Instruction]>) {
        match Rc::get_mut(code) {
            Some(code) => self.block(code),
            None => self.broken = true, // can't happen: what is read from a file isn't shared
        }
    }

    fn block(&mut self, code: &mut [Instruction]) {
        for instruction in code {
            match instruction {
                Instruction::SetField { accessor, value } => {
                    self.field_accessor(accessor);
                    self.node(value);
                },
                Instruction::SetVariable { accessor, value } => {
                    self.variable_accessor(accessor);
                    self.node(value);
                },
                Instruction::EvalExpression { node } => self.node(node),
                Instruction::IfElse { cond, if_body, else_body } => {
                    self.node(cond);
                    self.block(if_body);
                    self.block(else_body);
                },
                Instruction::LoopUntil { cond, body }
                | Instruction::LoopWhile { cond, body }
                | Instruction::Repeat { count: cond, body }
                | Instruction::With { target: cond, body } => {
                    self.node(cond);
                    self.block(body);
                },
                Instruction::LoopFor { cond, body, step } => {
                    self.node(cond);
                    self.block(body);
                    self.block(step);
                },
                Instruction::SetReturnValue { value } => self.node(value),
                Instruction::Switch { input, cases, body, .. } => {
                    self.node(input);
                    cases.iter_mut().for_each(|(value, _)| self.node(value));
                    self.block(body);
                },
                Instruction::GlobalVar { fields } => fields.iter_mut().for_each(|f| self.field(f)),
                Instruction::Return { .. } | Instruction::RuntimeError { .. } => (),
            }
        }
    }

    fn node(&mut self, node: &mut Node) {
        match node {
            Node::Constant { constant_id } => match self.constants.get(constant_id) {
                Some(new) => *constant_id = *new,
                None => *node = Node::RuntimeError { error: gml::Error::UnknownFunction("constant".into()) },
            },
            Node::Variable { accessor } => self.variable_accessor(accessor),
            Node::Field { accessor } => self.field_accessor(accessor),
            Node::ContextFunction { args, .. } => self.nodes(args),
            Node::StateFunction { args, .. } => self.nodes(args),
            Node::RoutineFunction { args, .. } => self.nodes(args),
            Node::ValueFunction { args, .. } => self.nodes(args),
            Node::Unary { child, .. } => self.node(child),
            Node::Binary { left, right, .. } => {
                self.node(left);
                self.node(right);
            },
            Node::Script { args, script_id } => {
                self.nodes(args);
                match self.scripts.get(script_id) {
                    Some(Ok(new)) => *script_id = *new,
                    // the new mod doesn't have it: an error only if the game gets to use it
                    Some(Err(name)) => {
                        *node = Node::RuntimeError { error: gml::Error::UnknownFunction(name.clone()) };
                    },
                    None => self.broken = true,
                }
            },
            Node::ExtensionFunction { args, id } => {
                self.nodes(args);
                match self.extensions.get(id) {
                    Some(new) => *id = *new,
                    None => *node = Node::RuntimeError { error: gml::Error::UnknownFunction("extension".into()) },
                }
            },
            Node::Literal { .. } | Node::RuntimeError { .. } => (),
        }
    }

    fn nodes(&mut self, nodes: &mut [Node]) {
        nodes.iter_mut().for_each(|n| self.node(n));
    }

    fn field_accessor(&mut self, accessor: &mut FieldAccessor) {
        self.field(&mut accessor.index);
        self.array(&mut accessor.array);
        self.owner(&mut accessor.owner);
    }

    fn variable_accessor(&mut self, accessor: &mut VariableAccessor) {
        self.array(&mut accessor.array);
        self.owner(&mut accessor.owner);
    }

    fn array(&mut self, array: &mut ArrayAccessor) {
        match array {
            ArrayAccessor::None => (),
            ArrayAccessor::Single(a) => self.node(a),
            ArrayAccessor::Double(a, b) => {
                self.node(a);
                self.node(b);
            },
        }
    }

    fn owner(&mut self, owner: &mut InstanceIdentifier) {
        if let InstanceIdentifier::Expression(node) = owner {
            self.node(node);
        }
    }

    fn tree(&mut self, tree: &mut Tree) {
        let links = RefCell::new(self);
        tree.visit_code(|node| links.borrow_mut().node(node), |code| links.borrow_mut().code(code));
    }

    fn assets(&mut self, assets: &mut Assets) {
        for tree in assets.objects.iter().flatten().flat_map(|o| o.events.iter()).flat_map(|map| map.values()) {
            self.tree(&mut tree.borrow_mut());
        }
        for room in assets.rooms.iter_mut().flatten() {
            let codes = room.instances.iter_mut().map(|i| &mut i.creation);
            for code in codes.chain([&mut room.creation_code]).flatten() {
                self.code(code);
            }
        }
    }
}

impl Game {
    /// Gets a state ready for this game: its moment, with the code of the game that is open.
    /// `changes`: the code that had changed when it was saved, if the state says so.
    /// The error is for the player.
    pub fn relink_state(&mut self, state: &mut SaveState, changes: Option<&BTreeSet<Place>>) -> Result<(), String> {
        let original = self.original.as_ref().ok_or("El estado es de otra version del mod")?;
        if state.game_id != self.game_id || state.gm_version != self.gm_version {
            return Err("El estado es de otro juego".into())
        }
        let (_, stock) = self.renderer.stock_counts();
        if !original.names.fits(&Names::of(&state.assets), stock as i32) {
            return Err("El estado es de un mod con otros objetos o imagenes y no se puede adaptar".into())
        }

        let names: Vec<_> = state.assets.scripts.iter().map(|s| s.as_ref().map(|s| s.name.clone())).collect();
        let mut links = Links::new(&state.compiler, &mut self.compiler, &names);
        links.assets(&mut state.assets);
        links.variables(&mut state.globals.fields);
        for mut id in std::mem::take(&mut state.globalvars) {
            links.field(&mut id);
            state.globalvars.insert(id);
        }
        for room in state.stored_rooms.iter_mut().chain([&mut state.room]) {
            for instance in room.instance_list.all_mut() {
                links.variables(instance.fields.get_mut());
            }
        }
        if links.broken {
            return Err("El estado esta danado".into())
        }

        // changed by the state and not by this game: those stay as the state has them
        let ours = original.changes(&self.assets);
        let kept: BTreeSet<Place> = match changes {
            Some(changes) => changes.clone(),
            // a state from before this was written down: whatever isn't like the game's file
            None => original.changes(&state.assets),
        };
        let kept = |place: Place| kept.contains(&place) && !ours.contains(&place);

        for (i, (object, ours)) in state.assets.objects.iter_mut().zip(&self.assets.objects).enumerate() {
            if let (Some(object), Some(ours)) = (object, ours) {
                merge_events(i, object, ours, kept);
            }
        }
        for (i, (room, ours)) in state.assets.rooms.iter_mut().zip(&self.assets.rooms).enumerate() {
            if let (Some(room), Some(ours)) = (room, ours) {
                if !kept(Place::Room(i)) {
                    room.creation_code = ours.creation_code.clone();
                    room.instances = ours.instances.clone();
                }
            }
        }
        state.assets.scripts = self.assets.scripts.clone();
        state.assets.triggers = self.assets.triggers.clone();
        state.assets.timelines = self.assets.timelines.clone();
        state.event_holders = Default::default();
        Self::fill_event_holders(&mut state.event_holders, &state.assets.objects);
        state.custom_draw_objects = Self::objects_that_draw(&state.event_holders);

        // what belongs to the open game
        state.compiler = self.compiler.clone();
        state.included_files = self.included_files.clone();
        state.uninit_fields_are_zero = self.uninit_fields_are_zero;
        state.uninit_args_are_zero = self.uninit_args_are_zero;
        Ok(())
    }
}

fn merge_events(index: usize, object: &mut Object, ours: &Object, kept: impl Fn(Place) -> bool) {
    for (kind, (events, ours)) in object.events.iter_mut().zip(&ours.events).enumerate() {
        let mut merged: HashMap<_, _> =
            ours.iter().filter(|(n, _)| !kept(Place::Event(index, kind, **n))).map(|(n, t)| (*n, t.clone())).collect();
        merged.extend(std::mem::take(events).into_iter().filter(|(n, _)| kept(Place::Event(index, kind, *n))));
        *events = merged;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = r#"
        var n, i; n = 0;
        for (i = 0; i < 3; i += 1) { n += vida[i, nivel] * Doble(FUERZA); }
        if (nombre == "pika") { with (otro.dueno) { vida[0] = Doble(global.oro); exit; } } else mote = "x";
        switch (nivel) { case Doble(1): oro = 1; break; default: globalvar oro2; oro2 = -oro; }
        repeat (nivel) { while (vida < 3) vida += 1; do { vida -= 1; } until (vida < 0); }
        return Viejo(nivel);
    "#;

    fn compiler(fields: &[&str], scripts: &[&str], constants: &[&str]) -> Compiler {
        let mut c = Compiler::new();
        fields.iter().for_each(|f| drop(c.get_field_id(f.as_bytes())));
        scripts.iter().enumerate().for_each(|(i, s)| c.register_script(s.as_bytes().into(), i));
        constants.iter().enumerate().for_each(|(i, s)| c.register_user_constant(s.as_bytes().into(), i));
        c
    }

    fn names(list: &[&str]) -> Vec<Option<gml::String>> {
        list.iter().map(|s| Some(gml::String::from(*s))).collect()
    }

    #[test]
    fn code_of_another_compiler_ends_up_like_compiled_here() {
        let old = ["Otro", "Doble", "Viejo"];
        let mut from = compiler(&["a", "nivel"], &old, &["X", "FUERZA"]);
        let mut to = compiler(&["oro", "b", "vida", "dueno"], &["Viejo", "Nuevo", "Doble"], &["FUERZA"]);
        let mut code = from.compile(CODE.as_bytes()).unwrap();
        let mut links = Links::new(&from, &mut to, &names(&old));
        links.code(&mut code);
        assert!(!links.broken);
        assert_eq!(mark_of(&code), mark_of(&to.compile(CODE.as_bytes()).unwrap()));
        // and it wasn't the same to begin with
        assert_ne!(mark_of(&code), mark_of(&from.compile(CODE.as_bytes()).unwrap()));
    }

    #[test]
    fn variables_keep_their_names() {
        let from = compiler(&["a", "nivel", "oro"], &[], &[]);
        let mut to = compiler(&["oro", "a"], &[], &[]);
        let mut links = Links::new(&from, &mut to, &[]);
        let mut fields: HashMap<usize, Field> = (0..3).map(|i| (i, Field::new(0, (i as i32).into()))).collect();
        links.variables(&mut fields);
        let value = |to: &Compiler, name: &str| f64::from(fields[&to.find_field_id(name.as_bytes()).unwrap()].get(0).unwrap());
        assert_eq!((value(&to, "a"), value(&to, "nivel"), value(&to, "oro")), (0.0, 1.0, 2.0));
        assert!(!links.broken && fields.len() == 3);
        links.field(&mut 99);
        assert!(links.broken);
    }

    #[test]
    fn a_script_that_is_gone_is_only_an_error_when_used() {
        let mut from = compiler(&[], &["Viejo"], &[]);
        let mut to = compiler(&[], &["Nuevo"], &[]);
        let mut code = from.compile(b"Viejo(1);").unwrap();
        let mut links = Links::new(&from, &mut to, &names(&["Viejo"]));
        links.code(&mut code);
        assert!(!links.broken);
        assert!(matches!(&code[0], Instruction::EvalExpression { node: Node::RuntimeError { .. } }));
    }

    #[test]
    fn places_as_text() {
        for place in [Place::Event(3, 2, 6), Place::Room(717)] {
            assert_eq!(Place::from_text(&place.to_text()), Some(place));
        }
        for text in ["", "o1.2", "o1.2.3.4", "s", "x5", "s-1"] {
            assert_eq!(Place::from_text(text), None, "{text}");
        }
    }
}
