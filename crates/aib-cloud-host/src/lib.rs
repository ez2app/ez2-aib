//! Host-side primitives shared by the command entry points.

pub mod site_operation_people;
pub mod site_operation_proof;

pub mod site_operation_quota;

#[cfg(unix)]
pub mod site_operation_replay;
