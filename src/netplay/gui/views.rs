//! Complete and compact card and player views used by the GUI protocol.
use super::{Arguments, GuiEvent, InlineArguments, OBJECT_ARRAY};
use crate::netplay::{
    BASE_HANDLE, Event, MAX_ARRAY, invalid,
    object_stream::{Class, Object, TrackedView, Value},
    read_array, read_descriptor, read_wire, write_descriptor,
};
use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::sync::Arc;

const ID_REF: &str = "forge.gamemodes.net.TrackableSerializer$IdRef";
const LIST_PROXY: &str = "java.util.CollSer";

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ViewKey {
    Card(i32),
    Player(i32),
}

pub struct HostView {
    pub key: ViewKey,
    consumers: HashSet<u32>,
}

impl HostView {
    pub fn new(key: ViewKey) -> Self {
        Self {
            key,
            consumers: HashSet::new(),
        }
    }
    pub fn register_consumer(&mut self, consumer: u32) {
        self.consumers.insert(consumer);
    }
}

/// The client tracker may replace the view for an existing card ID when a zone change arrives.
pub struct ViewTracker<V>(HashMap<ViewKey, Arc<V>>);
impl<V> Default for ViewTracker<V> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}
impl<V> ViewTracker<V> {
    pub fn put(&mut self, key: ViewKey, value: Arc<V>) {
        self.0.insert(key, value);
    }
    pub fn get(&self, key: ViewKey) -> Option<Arc<V>> {
        self.0.get(&key).cloned()
    }
}

/// A single protocol argument, either one view or an immutable Java list of views.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ViewArg<V> {
    Single(V),
    List(Vec<V>),
}

impl GuiEvent {
    /// Returns None when the recipient needs full objects. A server may reference a card only after
    /// that card's properties were sent to this particular consumer. Players always use references.
    pub fn with_view_refs<V>(
        id: i32,
        method: &str,
        host: &ViewTracker<V>,
        consumer: Option<u32>,
        arg: ViewArg<&HostView>,
    ) -> io::Result<Option<Self>> {
        if matches!(method, "setGameView" | "openView") {
            return Ok(None);
        }
        let views = match &arg {
            ViewArg::Single(view) => std::slice::from_ref(view),
            ViewArg::List(views) => views.as_slice(),
        };
        let mut has_card = false;
        for view in views {
            if matches!(view.key, ViewKey::Card(_)) {
                let known = consumer.map_or_else(
                    || host.0.contains_key(&view.key),
                    |c| view.consumers.contains(&c),
                );
                if !known {
                    return Ok(None);
                }
                has_card = true;
            }
        }
        let deferred = has_card && consumer.is_some() && method != "applyDelta";
        let keys = match arg {
            ViewArg::Single(view) => ViewArg::Single(view.key),
            ViewArg::List(views) => ViewArg::List(views.iter().map(|view| view.key).collect()),
        };
        let arguments = encode_argument(&keys, deferred)?;
        Ok(Some(Self {
            id,
            method: method.to_owned(),
            arguments,
        }))
    }

    /// Send compact references when the recipient knows the views, or a full snapshot.
    pub fn with_views(
        id: i32,
        method: &str,
        host: &ViewTracker<TrackedView>,
        consumer: Option<u32>,
        arg: ViewArg<&HostView>,
    ) -> io::Result<Self> {
        if let Some(call) = Self::with_view_refs(id, method, host, consumer, arg.clone())? {
            return Ok(call);
        }
        if method == "setGameView" {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "expected a full game view",
            ));
        }
        let snapshot = |view: &HostView| {
            let data = host
                .get(view.key)
                .ok_or_else(|| invalid("host is missing a full view"))?;
            if view.key != data.key() {
                return Err(invalid("host view does not match the tracker key"));
            }
            Ok(Some(Arc::new(Value::TrackedView(data))))
        };
        let full = match arg {
            ViewArg::Single(view) if method != "openView" => snapshot(view)?,
            ViewArg::List(players) if method == "openView" => {
                if players
                    .iter()
                    .any(|view| !matches!(view.key, ViewKey::Player(_)))
                {
                    return Err(invalid("openView requires player views"));
                }
                let values = players
                    .into_iter()
                    .map(snapshot)
                    .collect::<io::Result<_>>()?;
                Some(Arc::new(Value::TrackableCollection(Some(Arc::new(
                    Value::List(values),
                )))))
            }
            ViewArg::Single(_) => return Err(invalid("openView requires a player collection")),
            ViewArg::List(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "unsupported full GUI view list",
                ));
            }
        };
        Ok(Self {
            id,
            method: method.to_owned(),
            arguments: Arguments::Inline(InlineArguments::from_objects(&[full])?),
        })
    }

    /// Receive views and install the full player snapshots carried by openView.
    pub fn receive_views(
        self,
        client: &mut ViewTracker<TrackedView>,
    ) -> io::Result<ReceivedGui<TrackedView>> {
        let full = matches!(&self.arguments, Arguments::Inline(args)
            if args.len() == 1 && [Class::CardView, Class::PlayerView, Class::TrackableCollection]
                .iter().any(|class| args.starts_with_object_class(class.name())));
        if !full {
            if self.method == "openView" {
                return Err(invalid("expected a full player collection"));
            }
            return receive_references(self, client);
        }

        let argument = self
            .object_arguments()?
            .pop()
            .ok_or_else(|| invalid("missing full view"))?;
        let views = if self.method == "openView" {
            let Some(Value::TrackableCollection(list)) = argument.as_deref() else {
                return Err(invalid("expected a full player collection"));
            };
            let Some(Value::List(players)) = list.as_deref() else {
                return Err(invalid("expected a list of player views"));
            };
            let mut keys = HashSet::new();
            let players = players
                .iter()
                .map(|value| {
                    let view = full_view(value)?;
                    let key = view.key();
                    if !matches!(key, ViewKey::Player(_)) || !keys.insert(key) {
                        return Err(invalid("invalid player in the full view collection"));
                    }
                    Ok((key, view))
                })
                .collect::<io::Result<Vec<_>>>()?;
            ViewArg::List(
                players
                    .into_iter()
                    .map(|(key, view)| {
                        client.put(key, Arc::clone(&view));
                        Some(view)
                    })
                    .collect(),
            )
        } else {
            ViewArg::Single(Some(full_view(&argument)?))
        };
        Ok(ReceivedGui {
            id: self.id,
            method: self.method,
            argument: ReceivedViews::Immediate(views),
        })
    }
}

impl TrackedView {
    pub fn key(&self) -> ViewKey {
        match self {
            Self::Card { fields, .. } => ViewKey::Card(fields.id),
            Self::Player(fields) => ViewKey::Player(fields.id),
        }
    }
}

fn full_view(value: &Object) -> io::Result<Arc<TrackedView>> {
    match value.as_deref() {
        Some(Value::TrackedView(view)) => Ok(Arc::clone(view)),
        _ => Err(invalid("expected a full card or player view")),
    }
}

/// The immediate variant already owns the views that existed at receive time.
pub enum ReceivedViews<V> {
    Immediate(ViewArg<Option<Arc<V>>>),
    Deferred(Vec<u8>),
}

impl<V> ReceivedViews<V> {
    pub fn resolve(self, client: &ViewTracker<V>) -> io::Result<ViewArg<Option<Arc<V>>>> {
        match self {
            Self::Immediate(value) => Ok(value),
            Self::Deferred(bytes) => {
                let mut input = bytes.as_slice();
                if read_array::<5>(&mut input)? != [0xac, 0xed, 0, 5, 0x75]
                    || read_descriptor(&mut input)? != OBJECT_ARRAY
                    || read_array::<4>(&mut input)? != 1_i32.to_be_bytes()
                {
                    return Err(invalid("expected a deferred one-argument object array"));
                }
                decode_argument(input, 2, client)
            }
        }
    }
}

pub struct ReceivedGui<V> {
    pub id: i32,
    pub method: String,
    pub argument: ReceivedViews<V>,
}

pub fn read_gui_views<V>(
    input: &mut impl Read,
    max_frame_size: usize,
    client: &ViewTracker<V>,
) -> io::Result<Option<ReceivedGui<V>>> {
    let Some(event) = read_wire(input, max_frame_size)? else {
        return Ok(None);
    };
    let Event::Gui(call) = event else {
        return Err(invalid("expected GUI message"));
    };
    receive_references(call, client).map(Some)
}

fn receive_references<V>(call: GuiEvent, client: &ViewTracker<V>) -> io::Result<ReceivedGui<V>> {
    let argument = match call.arguments {
        Arguments::Deferred(bytes) => ReceivedViews::Deferred(bytes),
        Arguments::Inline(args) if args.count == 1 => {
            ReceivedViews::Immediate(decode_argument(&args.elements, 8, client)?)
        }
        _ => return Err(invalid("expected one GUI view argument")),
    };
    Ok(ReceivedGui {
        id: call.id,
        method: call.method,
        argument,
    })
}

fn write_handle(out: &mut Vec<u8>, index: u32) {
    out.push(0x71);
    out.extend_from_slice(&(BASE_HANDLE + index).to_be_bytes());
}

fn encode_argument(keys: &ViewArg<ViewKey>, deferred: bool) -> io::Result<Arguments> {
    let mut elements = Vec::new();
    let mut next = if deferred { 2 } else { 8 };
    let list = matches!(keys, ViewArg::List(_));
    let keys = match keys {
        ViewArg::Single(key) => std::slice::from_ref(key),
        ViewArg::List(keys) => {
            if keys.len() > MAX_ARRAY {
                return Err(invalid("oversized GUI view list"));
            }
            elements.push(0x73);
            write_descriptor(&mut elements, LIST_PROXY)?;
            next += 2; // list descriptor and instance
            elements.extend_from_slice(&1_i32.to_be_bytes()); // immutable list tag
            elements.extend_from_slice(&[0x77, 4]); // writeObject block containing the element count
            elements.extend_from_slice(&(keys.len() as i32).to_be_bytes());
            keys.as_slice()
        }
    };
    let mut instances = HashMap::new();
    let descriptor = next;
    for &key in keys {
        if let Some(&index) = instances.get(&key) {
            write_handle(&mut elements, index);
            continue;
        }
        elements.push(0x73);
        if next == descriptor {
            write_descriptor(&mut elements, ID_REF)?;
            next += 1;
        } else {
            write_handle(&mut elements, descriptor);
        }
        instances.insert(key, next);
        next += 1;
        let (id, tag) = match key {
            ViewKey::Card(id) => (id, 0),
            ViewKey::Player(id) => (id, 1),
        };
        elements.extend_from_slice(&id.to_be_bytes());
        elements.push(tag);
    }
    if list {
        elements.push(0x78);
    }
    if deferred {
        let mut stream = vec![0xac, 0xed, 0, 5, 0x75];
        write_descriptor(&mut stream, OBJECT_ARRAY)?;
        stream.extend_from_slice(&1_i32.to_be_bytes());
        stream.extend_from_slice(&elements);
        Ok(Arguments::Deferred(stream))
    } else {
        Ok(Arguments::Inline(InlineArguments {
            array_class: OBJECT_ARRAY.to_owned(),
            count: 1,
            elements,
        }))
    }
}

fn read_key(input: &mut &[u8]) -> io::Result<ViewKey> {
    let id = i32::from_be_bytes(read_array(input)?);
    match read_array::<1>(input)? {
        [0] => Ok(ViewKey::Card(id)),
        [1] => Ok(ViewKey::Player(id)),
        _ => Err(invalid("unknown compact view type")),
    }
}

fn decode_argument<V>(
    mut input: &[u8],
    base: u32,
    client: &ViewTracker<V>,
) -> io::Result<ViewArg<Option<Arc<V>>>> {
    if read_array::<1>(&mut input)? != [0x73] {
        return Err(invalid("expected view or list object"));
    }
    let class = read_descriptor(&mut input)?;
    let result = if class == ID_REF {
        ViewArg::Single(client.get(read_key(&mut input)?))
    } else if class == LIST_PROXY {
        if read_array::<6>(&mut input)? != [0, 0, 0, 1, 0x77, 4] {
            return Err(invalid("expected immutable view list"));
        }
        let count = u32::from_be_bytes(read_array(&mut input)?) as usize;
        if count > MAX_ARRAY || count > input.len() {
            return Err(invalid("invalid view list length"));
        }
        let descriptor = BASE_HANDLE + base + 2;
        let mut instances = Vec::new();
        let mut views = Vec::with_capacity(count);
        for _ in 0..count {
            let key = match read_array::<1>(&mut input)? {
                [0x73] => {
                    if instances.is_empty() {
                        if read_descriptor(&mut input)? != ID_REF {
                            return Err(invalid("expected compact view descriptor"));
                        }
                    } else if read_array::<1>(&mut input)? != [0x71]
                        || u32::from_be_bytes(read_array(&mut input)?) != descriptor
                    {
                        return Err(invalid("invalid view descriptor reference"));
                    }
                    let key = read_key(&mut input)?;
                    instances.push(key);
                    key
                }
                [0x71] => {
                    let handle = u32::from_be_bytes(read_array(&mut input)?);
                    handle
                        .checked_sub(descriptor + 1)
                        .and_then(|i| instances.get(i as usize))
                        .copied()
                        .ok_or_else(|| invalid("invalid repeated view reference"))?
                }
                _ => return Err(invalid("expected list of compact views")),
            };
            views.push(client.get(key));
        }
        if read_array::<1>(&mut input)? != [0x78] {
            return Err(invalid("unterminated view list"));
        }
        ViewArg::List(views)
    } else {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("unsupported GUI view argument {class}"),
        ));
    };
    if !input.is_empty() {
        return Err(invalid("trailing view arguments"));
    }
    Ok(result)
}
