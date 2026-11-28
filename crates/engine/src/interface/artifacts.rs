use serde::{Deserialize, Serialize};

use super::ArtifactDto;
use crate::engine::{ArtifactEncoding, ArtifactPage};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactPageRequest {
    pub operation_id: i64,
    pub artifact_id: i64,
    pub offset: u64,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactEncodingDto {
    Utf8,
    Hex,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtifactPageDto {
    pub operation_id: i64,
    pub artifact: ArtifactDto,
    pub offset: u64,
    pub next_offset: Option<u64>,
    pub encoding: ArtifactEncodingDto,
    pub content: String,
}

pub fn artifact_page_dto(page: ArtifactPage) -> ArtifactPageDto {
    ArtifactPageDto {
        operation_id: page.operation_id.0,
        artifact: ArtifactDto {
            id: page.artifact.id,
            sha256: page.artifact.sha256,
            size: page.artifact.size,
            kind: page.artifact.kind,
        },
        offset: page.offset,
        next_offset: page.next_offset,
        encoding: match page.encoding {
            ArtifactEncoding::Utf8 => ArtifactEncodingDto::Utf8,
            ArtifactEncoding::Hex => ArtifactEncodingDto::Hex,
        },
        content: page.content,
    }
}
