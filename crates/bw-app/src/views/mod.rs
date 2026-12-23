//! The job lists clients show, held by the engine (ADR-0013): each view's
//! ordered members, with the versioned, positional changes that keep a
//! client's rows current. Pure state; reading the store and sending is the
//! caller's.

pub mod order;
