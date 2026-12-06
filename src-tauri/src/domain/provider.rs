use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    Vercel,
    Firebase,
    Netlify,
    Cloudflare,
    Supabase,
    Fly,
}

impl ProviderId {
    pub const ALL: [ProviderId; 6] = [
        Self::Vercel,
        Self::Firebase,
        Self::Netlify,
        Self::Cloudflare,
        Self::Supabase,
        Self::Fly,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vercel => "vercel",
            Self::Firebase => "firebase",
            Self::Netlify => "netlify",
            Self::Cloudflare => "cloudflare",
            Self::Supabase => "supabase",
            Self::Fly => "fly",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Vercel => "Vercel",
            Self::Firebase => "Firebase Hosting",
            Self::Netlify => "Netlify",
            Self::Cloudflare => "Cloudflare Pages",
            Self::Supabase => "Supabase",
            Self::Fly => "Fly.io",
        }
    }
}

impl fmt::Display for ProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ProviderId {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_lowercase().as_str() {
            "vercel" => Ok(Self::Vercel),
            "firebase" => Ok(Self::Firebase),
            "netlify" => Ok(Self::Netlify),
            "cloudflare" => Ok(Self::Cloudflare),
            "supabase" => Ok(Self::Supabase),
            "fly" => Ok(Self::Fly),
            other => Err(format!("proveedor desconocido: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_through_str() {
        for provider in ProviderId::ALL {
            assert_eq!(provider.as_str().parse::<ProviderId>().unwrap(), provider);
        }
    }

    #[test]
    fn serializes_as_lowercase_id() {
        assert_eq!(serde_json::to_value(ProviderId::Fly).unwrap(), "fly");
    }
}
