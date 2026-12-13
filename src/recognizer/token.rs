use super::{Heading, Section, Status, Token};
use std::{fmt, str::FromStr};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum TokenKind {
    Legal,
    Limited,
    WrongSet,
    AfterCutoff,
    UnknownCard,
    UnsupportedCard,
    UnsupportedSection,
    Text,
    Comment,
    DeckName,
    Section,
    Type,
    Rarity,
    ManaValue,
    Mana,
}
impl TokenKind {
    fn card_code(self) -> Option<&'static str> {
        Some(match self {
            Self::Legal => "LEGAL_CARD",
            Self::Limited => "LIMITED_CARD",
            Self::WrongSet => "CARD_FROM_NOT_ALLOWED_SET",
            Self::AfterCutoff => "CARD_FROM_INVALID_SET",
            _ => return None,
        })
    }
}
impl Token<'_> {
    pub fn kind(&self) -> TokenKind {
        use TokenKind as K;
        match self {
            Self::Card(t) => match t.status {
                Status::Legal => K::Legal,
                Status::WrongSet => K::WrongSet,
                Status::AfterCutoff => K::AfterCutoff,
                Status::Banned | Status::Restricted => K::Limited,
            },
            Self::UnknownCard(..) => K::UnknownCard,
            Self::UnsupportedCard(..) => K::UnsupportedCard,
            Self::UnsupportedSection(_) => K::UnsupportedSection,
            Self::Section(_) => K::Section,
            Self::DeckName(_) => K::DeckName,
            Self::Text(_) => K::Text,
            Self::Comment(_) => K::Comment,
            Self::Heading(h, _) => match h {
                Heading::Mana => K::Mana,
                Heading::ManaValue => K::ManaValue,
                Heading::Rarity => K::Rarity,
                Heading::Type => K::Type,
            },
        }
    }
    pub fn for_deck(&self) -> bool {
        matches!(
            self.kind(),
            TokenKind::Legal | TokenKind::Limited | TokenKind::DeckName
        )
    }
    pub fn section(&self) -> Option<Section> {
        match self {
            Self::Card(c) => c.section,
            _ => None,
        }
    }
    pub fn quantity(&self) -> u8 {
        match self {
            Self::Card(t) => t.quantity,
            Self::UnknownCard(_, n) | Self::UnsupportedCard(_, n) => *n,
            _ => 0,
        }
    }
    pub fn text(&self) -> String {
        match self {
            Self::Card(t) => format!(
                "{} [{}] #{}",
                t.paper.print.name, t.paper.edition.code, t.paper.print.collector
            ),
            Self::Section(s) => format!("{s:?}"),
            Self::UnknownCard(s, _)
            | Self::UnsupportedCard(s, _)
            | Self::DeckName(s)
            | Self::Text(s)
            | Self::Comment(s)
            | Self::UnsupportedSection(s)
            | Self::Heading(_, s) => s.clone(),
        }
    }
    pub fn key(&self) -> Option<TokenKey> {
        let Self::Card(t) = self else {
            return None;
        };
        Some(TokenKey {
            name: crate::card_request::with_foil(&t.paper.print.name, t.paper.foil),
            set: t.paper.edition.code.clone(),
            collector: t.paper.print.collector.clone(),
            section: t.section,
            kind: self.kind(),
            limited: match t.status {
                Status::Banned | Status::Restricted => Some(t.status),
                _ => None,
            },
        })
    }
}
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct TokenKey {
    pub name: String,
    pub set: String,
    pub collector: String,
    pub section: Option<Section>,
    pub kind: TokenKind,
    pub limited: Option<Status>,
}
impl fmt::Display for TokenKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}|{}|{}", self.name, self.set, self.collector)?;
        if let Some(section) = self.section {
            write!(f, "|D{section:?}")?;
        }
        write!(f, "|T{}", self.kind.card_code().ok_or(fmt::Error)?)?;
        match self.limited {
            Some(Status::Banned) => write!(f, "|LBANNED"),
            Some(Status::Restricted) => write!(f, "|LRESTRICTED"),
            None => Ok(()),
            _ => Err(fmt::Error),
        }
    }
}
impl FromStr for TokenKey {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut fields = s.split('|').peekable();
        let mut next = || {
            fields
                .next()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or("missing card key field")
        };
        let (name, set, collector) = (next()?, next()?, next()?);
        let section = fields
            .next_if(|s| s.starts_with('D'))
            .map(|s| Section::named(&s[1..]).ok_or("unknown section"))
            .transpose()?;
        let kind = match fields.next() {
            Some("TLEGAL_CARD") => TokenKind::Legal,
            Some("TLIMITED_CARD") => TokenKind::Limited,
            Some("TCARD_FROM_NOT_ALLOWED_SET") => TokenKind::WrongSet,
            Some("TCARD_FROM_INVALID_SET") => TokenKind::AfterCutoff,
            _ => return Err("unknown card token"),
        };
        let limited = if kind == TokenKind::Limited {
            Some(match fields.next() {
                Some("LBANNED") => Status::Banned,
                Some("LRESTRICTED") => Status::Restricted,
                _ => return Err("missing limit"),
            })
        } else {
            None
        };
        if fields.next().is_some() {
            return Err("unexpected key field");
        }
        Ok(Self {
            name,
            set,
            collector,
            section,
            kind,
            limited,
        })
    }
}
