//! Labelling and merging of the tracks of a recording ("Autres", "Moi")
//! into one transcription.

use crate::library::{DetailedSegment, Segment};

/// Label of the microphone track.
pub const LABEL_ME: &str = "Moi";
/// Label of the system or app sound track.
pub const LABEL_OTHERS: &str = "Autres";

/// The transcription of one track, in the order the tracks were recorded
/// ("Autres" first, then "Moi").
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Track {
    pub label: String,
    pub segments: Vec<DetailedSegment>,
    /// Voice name of each segment, when the voices were told apart. A
    /// missing entry counts as `None`.
    pub speakers: Vec<Option<String>>,
}

/// One transcription from several tracks. A segment with a voice name gets
/// it as its speaker and keeps its bare text; any other segment is prefixed
/// with the label of its track ("Moi : ..."). Sorted by start, then by track
/// rank. A single track is never prefixed.
///
/// Nothing is deduplicated and no echo between tracks is handled: the
/// tracks start together and are only interleaved.
pub fn merge(tracks: Vec<Track>) -> Vec<DetailedSegment> {
    let alone = tracks.len() < 2;
    let mut ranked: Vec<(usize, DetailedSegment)> = Vec::new();
    for (rank, track) in tracks.into_iter().enumerate() {
        let mut speakers = track.speakers.into_iter();
        for mut detailed in track.segments {
            match speakers.next().flatten() {
                Some(name) => detailed.segment.speaker = Some(name),
                None if alone || track.label.is_empty() => {}
                // The prefixed segment is a new one, as in the Swift code:
                // nothing has set a favorite or a speaker at this stage.
                None => {
                    detailed.segment = Segment::new(
                        format!("{} : {}", track.label, detailed.segment.text),
                        detailed.segment.start,
                        detailed.segment.end,
                    )
                }
            }
            ranked.push((rank, detailed));
        }
    }
    // Stable: segments of one track that start together keep their order.
    ranked.sort_by_key(|(rank, detailed)| (detailed.segment.start, *rank));
    ranked.into_iter().map(|(_, detailed)| detailed).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Word;

    fn detailed(text: &str, start: i64, end: i64) -> DetailedSegment {
        DetailedSegment {
            segment: Segment::new(text, start, end),
            words: vec![Word {
                text: text.into(),
                start,
                end,
            }],
        }
    }

    #[test]
    fn interleaves_by_start_then_track_rank() {
        let others = Track {
            label: LABEL_OTHERS.into(),
            segments: vec![
                detailed("Bonjour", 1200, 1900),
                detailed("On commence", 2100, 3000),
                detailed("Hum", 5000, 5200),
            ],
            speakers: vec![
                Some("Intervenant 1".into()),
                Some("Intervenant 2".into()),
                None,
            ],
        };
        let me = Track {
            label: LABEL_ME.into(),
            segments: vec![detailed("Salut", 2100, 2600), detailed("Oui", 800, 1000)],
            speakers: vec![],
        };
        let merged = merge(vec![others, me]);
        let texts: Vec<&str> = merged.iter().map(|d| d.segment.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Moi : Oui",
                "Bonjour",
                "On commence",
                "Moi : Salut",
                "Autres : Hum"
            ]
        );
        let speakers: Vec<Option<&str>> = merged
            .iter()
            .map(|d| d.segment.speaker.as_deref())
            .collect();
        assert_eq!(
            speakers,
            [
                None,
                Some("Intervenant 1"),
                Some("Intervenant 2"),
                None,
                None
            ]
        );
        // The words stay those of the track, without the prefix.
        assert_eq!(merged[0].words[0].text, "Oui");
        assert!(merged.iter().all(|d| !d.segment.favorite));
    }

    #[test]
    fn single_or_unlabelled_track_is_not_prefixed() {
        let alone = Track {
            label: LABEL_OTHERS.into(),
            segments: vec![detailed("Bonjour", 0, 900)],
            speakers: vec![None],
        };
        assert_eq!(merge(vec![alone])[0].segment.text, "Bonjour");
        let unlabelled = |text: &str| Track {
            label: String::new(),
            segments: vec![detailed(text, 0, 900)],
            speakers: vec![],
        };
        let merged = merge(vec![unlabelled("a"), unlabelled("b")]);
        assert_eq!(merged[0].segment.text, "a");
        assert_eq!(merged[1].segment.text, "b");
        assert!(merge(vec![]).is_empty());
    }
}
