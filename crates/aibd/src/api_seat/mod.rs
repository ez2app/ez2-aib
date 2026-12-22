//! API 金鑰開席 (Andy 12-22): a seat aibd itself speaks for, over a provider's API, paid with the
//! person's key ([`crate::vault`]).
//!
//! This is the first part: what a model costs and the most one message can ([`price`]), what is
//! sent and how an answer is read ([`chat`]). Nothing calls it yet and nothing is sent anywhere by
//! it.

pub mod chat;
pub mod price;
