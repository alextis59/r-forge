//! Scalar fields of the pinned Java lobby update stream.
use super::{AiOption, SlotSettings, SlotType, Update};
use crate::netplay::{
    BASE_HANDLE, JavaString, invalid, read_array, read_string, write_descriptor, write_string,
};
use std::{
    collections::{BTreeSet, HashMap},
    io,
};

const AI_OPTION: &str = "forge.ai.AIOption";
const SLOT_TYPE: &str = "forge.gamemodes.match.LobbySlotType";
const ENUM: &str = "java.lang.Enum";
const BOOL: &str = "java.lang.Boolean";
const EMPTY_SET: &str = "java.util.Collections$EmptySet";
const ENUM_SET: &str = "java.util.EnumSet$SerializationProxy";
const ENUM_ARRAY: &str = "[Ljava.lang.Enum;";
const IMMUTABLE_COLLECTION: &str = "java.util.CollSer";

impl SlotType {
    fn wire_name(self) -> &'static str {
        match self {
            Self::Local => "LOCAL",
            Self::Ai => "AI",
            Self::Open => "OPEN",
            Self::Remote => "REMOTE",
        }
    }

    fn from_wire(name: &str) -> io::Result<Self> {
        match name {
            "LOCAL" => Ok(Self::Local),
            "AI" => Ok(Self::Ai),
            "OPEN" => Ok(Self::Open),
            "REMOTE" => Ok(Self::Remote),
            _ => Err(invalid("unknown lobby slot type")),
        }
    }
}

impl AiOption {
    fn wire_name(self) -> &'static str {
        match self {
            Self::HybridSimulation => "USE_HYBRID_SIMULATION",
            Self::FullSimulation => "USE_FULL_SIMULATION",
        }
    }

    fn from_wire(name: &str) -> io::Result<Self> {
        match name {
            "USE_HYBRID_SIMULATION" => Ok(Self::HybridSimulation),
            "USE_FULL_SIMULATION" => Ok(Self::FullSimulation),
            _ => Err(invalid("unknown lobby AI option")),
        }
    }
}

impl Update {
    pub(in crate::netplay) fn write(&self, out: &mut Vec<u8>) -> io::Result<()> {
        let s = &self.settings;
        for value in [s.avatar, s.sleeve, s.team] {
            out.extend_from_slice(&value.unwrap_or(-1).to_be_bytes());
        }
        // Java emits primitive fields, then reference fields, in lexicographic order.
        for value in [
            &s.avatar_vanguard,
            &s.deck_name,
            &s.planar_deck_name,
            &s.scheme_deck_name,
        ] {
            write_string(out, value)?;
        }
        match &self.ai_options {
            None => out.push(0x70),
            Some(options) if options.is_empty() => {
                out.push(0x73);
                write_descriptor(out, EMPTY_SET)?;
            }
            Some(options) => {
                out.push(0x73);
                write_descriptor(out, ENUM_SET)?;
                out.push(0x76); // TC_CLASS
                write_enum_descriptor(out, AI_OPTION)?;
                out.push(0x75); // TC_ARRAY
                write_descriptor(out, ENUM_ARRAY)?;
                out.extend_from_slice(&(options.len() as i32).to_be_bytes());
                for option in options {
                    write_enum(out, AI_OPTION, option.wire_name())?;
                }
            }
        }
        write_string(out, &self.ai_profile)?;
        out.extend([0x70, 0x70]); // cards and deck
        for flag in [s.archenemy, s.dev_mode, s.ready] {
            match flag {
                None => out.push(0x70),
                Some(value) => {
                    out.push(0x73);
                    write_descriptor(out, BOOL)?;
                    out.push(u8::from(value));
                }
            }
        }
        write_string(out, &s.name)?;
        out.push(0x70); // section
        if let Some(slot_type) = self.slot_type {
            write_enum(out, SLOT_TYPE, slot_type.wire_name())?;
        } else {
            out.push(0x70);
        }
        Ok(())
    }

    pub(in crate::netplay) fn read(input: &mut &[u8]) -> io::Result<Self> {
        let mut reader = Reader {
            input,
            handles: vec![None; 2], // event descriptor and instance
            classes: HashMap::new(),
            booleans: HashMap::new(),
        };
        let avatar = reader.optional_i32()?;
        let sleeve = reader.optional_i32()?;
        let team = reader.optional_i32()?;
        let avatar_vanguard = reader.string()?;
        let deck_name = reader.string()?;
        let planar_deck_name = reader.string()?;
        let scheme_deck_name = reader.string()?;
        let ai_options = reader.ai_options()?;
        let ai_profile = reader.string()?;
        reader.empty_deck_field()?;
        reader.empty_deck_field()?;
        let archenemy = reader.boolean()?;
        let dev_mode = reader.boolean()?;
        let ready = reader.boolean()?;
        let name = reader.string()?;
        reader.empty_deck_field()?;
        let slot_type = if reader.input.first() == Some(&0x70) {
            reader.byte()?;
            None
        } else {
            Some(SlotType::from_wire(&reader.enumeration(SLOT_TYPE)?)?)
        };
        Ok(Self {
            settings: SlotSettings {
                name,
                avatar,
                sleeve,
                team,
                ready,
                dev_mode,
                archenemy,
                avatar_vanguard,
                deck_name,
                planar_deck_name,
                scheme_deck_name,
            },
            slot_type,
            ai_options,
            ai_profile,
        })
    }
}

fn write_enum(out: &mut Vec<u8>, class: &str, name: &str) -> io::Result<()> {
    out.push(0x7e);
    write_enum_descriptor(out, class)?;
    write_string(out, &Some(name.into()))
}

fn write_enum_descriptor(out: &mut Vec<u8>, class: &str) -> io::Result<()> {
    out.extend([0x72, 1]);
    JavaString::from(class).write_short(out)?;
    out.push(0x78);
    write_descriptor(out, ENUM)
}

struct Reader<'a, 'b> {
    input: &'a mut &'b [u8],
    // All Java stream handles share the same numbering, even across different kinds.
    handles: Vec<Option<JavaString>>,
    classes: HashMap<usize, &'static str>,
    booleans: HashMap<usize, bool>,
}

impl Reader<'_, '_> {
    fn byte(&mut self) -> io::Result<u8> {
        Ok(read_array::<1>(self.input)?[0])
    }

    fn expect(&mut self, expected: u8) -> io::Result<()> {
        if self.byte()? == expected {
            Ok(())
        } else {
            Err(invalid("unexpected lobby serialization token"))
        }
    }

    fn skip_handle(&mut self) -> usize {
        let index = self.handles.len();
        self.handles.push(None);
        index
    }

    fn reference(&mut self) -> io::Result<usize> {
        let handle = u32::from_be_bytes(read_array(self.input)?);
        handle
            .checked_sub(BASE_HANDLE)
            .map(|index| index as usize)
            .filter(|&index| index < self.handles.len())
            .ok_or_else(|| invalid("invalid lobby object reference"))
    }

    fn class(&mut self) -> io::Result<&'static str> {
        self.class_at_depth(0)
    }

    fn class_at_depth(&mut self, depth: u8) -> io::Result<&'static str> {
        match self.byte()? {
            0x71 => {
                let handle = self.reference()?;
                self.classes
                    .get(&handle)
                    .copied()
                    .ok_or_else(|| invalid("invalid lobby class reference"))
            }
            0x72 if depth < 2 => {
                self.expect(1)?;
                let name = JavaString::read_short(self.input)?;
                let class = [
                    AI_OPTION,
                    SLOT_TYPE,
                    ENUM,
                    BOOL,
                    EMPTY_SET,
                    ENUM_SET,
                    ENUM_ARRAY,
                    IMMUTABLE_COLLECTION,
                ]
                .into_iter()
                .find(|class| name.0.iter().copied().eq(class.encode_utf16()))
                .ok_or_else(|| invalid("unknown lobby class"))?;
                let handle = self.skip_handle();
                self.expect(0x78)?;
                if matches!(class, AI_OPTION | SLOT_TYPE) {
                    if self.class_at_depth(depth + 1)? != ENUM {
                        return Err(invalid("expected lobby enum superclass"));
                    }
                } else {
                    self.expect(0x70)?;
                }
                self.classes.insert(handle, class);
                Ok(class)
            }
            _ => Err(invalid("expected a lobby class descriptor")),
        }
    }

    fn optional_i32(&mut self) -> io::Result<Option<i32>> {
        let value = i32::from_be_bytes(read_array(self.input)?);
        Ok((value != -1).then_some(value))
    }

    fn string(&mut self) -> io::Result<Option<JavaString>> {
        read_string(self.input, &mut self.handles)
    }

    fn empty_deck_field(&mut self) -> io::Result<()> {
        if self.byte()? == 0x70 {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "lobby deck and card pool objects are unsupported",
            ))
        }
    }

    fn boolean(&mut self) -> io::Result<Option<bool>> {
        match self.byte()? {
            0x70 => Ok(None),
            0x71 => {
                let handle = self.reference()?;
                self.booleans
                    .get(&handle)
                    .copied()
                    .map(Some)
                    .ok_or_else(|| invalid("invalid lobby boolean reference"))
            }
            0x73 if self.class()? == BOOL => {
                let handle = self.skip_handle();
                let value = match self.byte()? {
                    0 => false,
                    1 => true,
                    _ => return Err(invalid("invalid lobby boolean")),
                };
                self.booleans.insert(handle, value);
                Ok(Some(value))
            }
            _ => Err(invalid("expected a lobby boolean")),
        }
    }

    fn enumeration(&mut self, class: &'static str) -> io::Result<String> {
        self.expect(0x7e)?;
        if self.class()? != class {
            return Err(invalid("unexpected lobby enum"));
        }
        self.skip_handle();
        let name = self
            .string()?
            .ok_or_else(|| invalid("missing lobby enum name"))?;
        String::from_utf16(&name.0).map_err(|_| invalid("invalid lobby enum name"))
    }

    fn ai_options(&mut self) -> io::Result<Option<BTreeSet<AiOption>>> {
        match self.byte()? {
            0x70 => Ok(None),
            0x73 => {
                let class = self.class()?;
                self.skip_handle();
                if class == EMPTY_SET {
                    return Ok(Some(BTreeSet::new()));
                }
                match class {
                    ENUM_SET => {
                        self.expect(0x76)?;
                        if self.class()? != AI_OPTION {
                            return Err(invalid("expected a set of lobby AI options"));
                        }
                        self.skip_handle();
                        self.expect(0x75)?;
                        if self.class()? != ENUM_ARRAY {
                            return Err(invalid("expected lobby AI option array"));
                        }
                        self.skip_handle();
                        self.ai_option_elements().map(Some)
                    }
                    IMMUTABLE_COLLECTION => {
                        // Set.of uses CollSer tag 2 and a block containing the element count.
                        if read_array::<4>(self.input)? != 2_i32.to_be_bytes() {
                            return Err(invalid("expected an immutable lobby AI option set"));
                        }
                        self.expect(0x77)?;
                        self.expect(4)?;
                        let options = self.ai_option_elements()?;
                        self.expect(0x78)?;
                        Ok(Some(options))
                    }
                    _ => Err(invalid("unsupported lobby AI option set")),
                }
            }
            _ => Err(invalid("expected lobby AI options")),
        }
    }

    fn ai_option_elements(&mut self) -> io::Result<BTreeSet<AiOption>> {
        let count = u32::from_be_bytes(read_array(self.input)?);
        if count > 2 {
            return Err(invalid("too many lobby AI options"));
        }
        let mut options = BTreeSet::new();
        for _ in 0..count {
            let option = AiOption::from_wire(&self.enumeration(AI_OPTION)?)?;
            if !options.insert(option) {
                return Err(invalid("duplicate lobby AI option"));
            }
        }
        Ok(options)
    }
}
