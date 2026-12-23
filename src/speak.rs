//! Les voix possibles. Toutes les fonctions sont bloquantes et rendent un fichier audio.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use crate::tts;
use windows::{
    core::HSTRING,
    Media::SpeechSynthesis::SpeechSynthesizer,
    Storage::Streams::DataReader,
};

const VOICEBOX: &str = "http://127.0.0.1:17493";
const ELEVEN: &str = "https://api.elevenlabs.io";
const MAX_AUDIO: u64 = 20 * 1024 * 1024;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    #[serde(rename = "nova")]
    Trix,
    Windows,
    Voicebox,
    Elevenlabs,
}

#[derive(Serialize, Debug)]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub french: bool,
}

fn agent(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}

fn eleven_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(401 | 403) => "ElevenLabs refuse la clé, ou elle n'a pas les droits nécessaires.".into(),
        ureq::Error::StatusCode(402 | 429) => "Quota ElevenLabs atteint.".into(),
        ureq::Error::StatusCode(code) => format!("ElevenLabs a répondu avec l'erreur {code}."),
        _ => "ElevenLabs est injoignable.".into(),
    }
}

fn voicebox_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(code) => format!("Voicebox a répondu avec l'erreur {code}."),
        _ => "Voicebox ne répond pas. Ouvre l'application Voicebox.".into(),
    }
}

pub fn voices(engine: Engine, voice: Option<String>, key: Option<&str>) -> Result<Vec<Voice>, String> {
    if engine == Engine::Trix {
        if !tts::present() {
            return Err("La voix intégrée n'est pas installée.".into());
        }
        std::thread::spawn(move || tts::warm_up(voice.as_deref()));
        return Ok(tts::VOICES.iter().map(|(id, name)| Voice { id: (*id).into(), name: (*name).into(), french: true }).collect());
    }
    let mut list = match engine {
        Engine::Trix => unreachable!(),
        Engine::Windows => windows_voices().map_err(|e| e.message())?,
        Engine::Voicebox => {
            let profiles: Vec<Value> = agent(10)
                .get(format!("{VOICEBOX}/profiles"))
                .call()
                .map_err(voicebox_error)?
                .body_mut()
                .read_json()
                .map_err(voicebox_error)?;
            profiles
                .iter()
                .filter_map(|p| {
                    Some(Voice {
                        id: p["id"].as_str()?.to_owned(),
                        name: p["name"].as_str()?.to_owned(),
                        french: p["language"] == "fr",
                    })
                })
                .collect()
        }
        Engine::Elevenlabs => {
            let key = key.ok_or("Enregistre d'abord ta clé ElevenLabs.")?;
            let page: Value = agent(15)
                .get(format!("{ELEVEN}/v2/voices?page_size=100"))
                .header("xi-api-key", key)
                .call()
                .map_err(eleven_error)?
                .body_mut()
                .read_json()
                .map_err(eleven_error)?;
            parse_eleven(&page)
        }
    };
    list.sort_by_key(|v| (!v.french, v.name.to_lowercase()));
    Ok(list)
}

fn parse_eleven(page: &Value) -> Vec<Voice> {
    let is_fr = |v: &Value| {
        v.as_str().is_some_and(|s| {
            let s = s.to_lowercase();
            s == "fr" || s.starts_with("fr-") || s == "french"
        })
    };
    page["voices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            Some(Voice {
                id: v["voice_id"].as_str()?.to_owned(),
                name: v["name"].as_str()?.to_owned(),
                french: is_fr(&v["labels"]["language"])
                    || v["verified_languages"].as_array().into_iter().flatten().any(|l| is_fr(&l["language"])),
            })
        })
        .collect()
}

fn windows_voices() -> windows::core::Result<Vec<Voice>> {
    let mut out = Vec::new();
    for v in SpeechSynthesizer::AllVoices()? {
        if v.Language()?.to_string().starts_with("fr") {
            out.push(Voice { id: v.Id()?.to_string(), name: v.DisplayName()?.to_string(), french: true });
        }
    }
    Ok(out)
}

pub fn say(engine: Engine, voice: &str, text: &str, key: Option<&str>) -> Result<Vec<u8>, String> {
    match engine {
        Engine::Trix => tts::say(voice, text),
        Engine::Windows => say_windows(voice, text).map_err(|e| e.message()),
        Engine::Voicebox => {
            if voice.is_empty() {
                return Err("Choisis d'abord un profil Voicebox.".into());
            }
            agent(90)
                .post(format!("{VOICEBOX}/generate/stream"))
                // Le même tirage à chaque phrase : une voix décrite garde mieux son timbre.
                .send_json(json!({ "profile_id": voice, "text": text, "language": "fr", "seed": 7 }))
                .map_err(voicebox_error)?
                .body_mut()
                .with_config()
                .limit(MAX_AUDIO)
                .read_to_vec()
                .map_err(voicebox_error)
        }
        Engine::Elevenlabs => {
            let key = key.ok_or("Enregistre d'abord ta clé ElevenLabs.")?;
            if voice.is_empty() || !voice.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err("Choisis d'abord une voix ElevenLabs.".into());
            }
            say_eleven(ELEVEN, voice, text, key)
        }
    }
}

/// Envoie la phrase à dire, la clé et le nom de la voix. Rien d'autre : ni données brutes du jeu, ni son du micro, ni phrase secrète.
fn say_eleven(server: &str, voice: &str, text: &str, key: &str) -> Result<Vec<u8>, String> {
    let call = |model: &str| {
        agent(30)
            .post(format!("{server}/v1/text-to-speech/{voice}?output_format=mp3_44100_64"))
            .header("xi-api-key", key)
            .send_json(json!({ "text": text, "model_id": model, "language_code": "fr" }))
    };
    // Certaines voix n'acceptent pas le modèle le plus récent.
    let mut response = match call("eleven_v4_turbo") {
        Err(ureq::Error::StatusCode(400 | 422)) => call("eleven_flash_v2_5"),
        other => other,
    }
    .map_err(eleven_error)?;
    response.body_mut().with_config().limit(MAX_AUDIO).read_to_vec().map_err(eleven_error)
}

fn say_windows(voice: &str, text: &str) -> windows::core::Result<Vec<u8>> {
    let synth = SpeechSynthesizer::new()?;
    let all: Vec<_> = SpeechSynthesizer::AllVoices()?.into_iter().collect();
    let french = |v: &&windows::Media::SpeechSynthesis::VoiceInformation| {
        v.Language().is_ok_and(|l| l.to_string().starts_with("fr"))
    };
    let chosen = all
        .iter()
        .find(|v| v.Id().is_ok_and(|id| id.to_string() == voice))
        .or_else(|| all.iter().find(french));
    if let Some(v) = chosen {
        synth.SetVoice(v)?;
    }
    let stream = synth.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.get()?;
    let size = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.get()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un faux ElevenLabs sur ce PC note tout ce qu'il reçoit : la phrase, la clé et la voix, rien de plus.
    #[test]
    fn elevenlabs_ne_recoit_que_la_phrase_a_dire() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        let seen = std::thread::spawn(move || {
            let (mut link, _) = server.accept().unwrap();
            let (mut got, mut part) = (Vec::new(), [0; 4096]);
            loop {
                let n = link.read(&mut part).unwrap();
                got.extend(&part[..n]);
                let text = String::from_utf8_lossy(&got).into_owned();
                if n == 0 || text.split_once("\r\n\r\n").is_some_and(|(_, body)| body.contains('}')) {
                    link.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 3\r\n\r\nmp3").unwrap();
                    return text;
                }
            }
        });
        assert_eq!(say_eleven(&address, "voix1", "Bouclier droit à 38 %.", "cle").unwrap(), b"mp3");
        let seen = seen.join().unwrap();
        let (head, body) = seen.split_once("\r\n\r\n").unwrap();
        let start = body.find('{').unwrap();
        let sent: Value = serde_json::from_str(&body[start..=body.rfind('}').unwrap()]).unwrap();
        assert_eq!(sent, json!({ "text": "Bouclier droit à 38 %.", "model_id": "eleven_v4_turbo", "language_code": "fr" }));
        let mut lines = head.lines();
        assert_eq!(lines.next(), Some("POST /v1/text-to-speech/voix1?output_format=mp3_44100_64 HTTP/1.1"));
        for line in lines {
            let name = line.split(':').next().unwrap().to_lowercase();
            assert!(["host", "xi-api-key", "content-type", "content-length", "transfer-encoding", "user-agent", "accept", "accept-encoding"].contains(&name.as_str()), "{line}");
        }
    }

    #[test]
    fn la_voix_windows_produit_un_wav() {
        let wav = say(Engine::Windows, "", "Bouclier droit à 38 %.", None).unwrap();
        assert!(wav.starts_with(b"RIFF") && wav.len() > 10_000);
    }

    #[test]
    fn reconnait_les_voix_francaises_d_elevenlabs() {
        let page = json!({ "voices": [
            { "voice_id": "a", "name": "A", "labels": { "accent": "american" }, "verified_languages": null },
            { "voice_id": "b", "name": "B", "labels": {}, "verified_languages": [{ "language": "fr", "model_id": "m" }] },
        ]});
        let french: Vec<_> = parse_eleven(&page).into_iter().map(|v| v.french).collect();
        assert_eq!(french, [false, true]);
    }
}
