use crate::{Proof, Result, balanced, require};
use std::path::Path;
use std::process::Command;

pub fn check(proof: &Proof, host: &Path) -> Result<()> {
    let text = proof.run("full", Command::new(host).arg("--full"), None)?;
    require(&text, "AC2 raw declarations passed")?;
    require(&text, "AC4 managed wrappers passed")?;
    require(&text, "AC5 managed Result and nil service passed")?;
    require(&text, "AC6 callback containment and Drop passed")?;
    require(&text, "AC8 Wire ownership and record keys passed")?;
    require(&text, "AC9 same-bits Wire values passed")?;
    balanced(&text, "ALLOC counts")?;
    let text = proof.run("panic-boundary", Command::new(host).arg("--panic-boundary"), None)?;
    require(&text, "PASS generated panic boundary cases=7 raw_controls=5 protocol_controls=6 finally=true payload_drop=true")?;
    require(&text, "PASS generated panic arity zero=2 pair=2 five=2 ordered=true single_call=true unchanged_result=true")?;
    require(
        &text,
        "PASS generated unit panic boundary normal=2 panic=2 raw_controls=3 protocol_controls=6 ordered=true single_call=true guard_cleanup=true payload_drop=true",
    )?;
    require(&text, "PASS generated u32 panic boundary values=0,2147483647,2147483648,4294967295 mixed_order=true raw_sentinel=true single_call=true payload_drop=true")?;
    require(
        &text,
        "PASS generated scalar panic boundary values=13 mixed_order=true raw_sentinels=13 single_call=true guard_cleanup=true payload_cleanup=true recovery=true",
    )?;
    require(&text, "PASS panic boundary samebits=5 pod_records=7 tags=4 calls=38 raw_sentinels=17 panic_once=true guard_cleanup=true payload_cleanup=true")?;
    require(&text, "PASS panic boundary borrowed=6 managed=5 callbacks=5 fnptr=1 calls=39 raw_sentinels=11 payloads=23 cleanup=true recovery=true")?;
    require(
        &text,
        "PASS panic boundary Wire nested=true vec_map=true option=true samebits=true record_key=true malformed=true calls=19 raw_sentinels=6 panic=12 cleanup=true",
    )?;
    require(
        &text,
        "PASS panic boundary setup cleanup two_strings=true second_conversion=true first_rust_alloc=1 first_rust_free=1 body_calls=0 delphi_temp_cleanup=true",
    )?;
    require(
        &text,
        "PASS native service callback_ctor normal=true callback_primary=true owner_drop_once=true secondary_drop_panic=true method_poison=true reentrant_close=true deferred_destroy=true allocation_failure=true no_leak=true",
    )?;
    require(&text, "PASS native pointer services unique_zst=2 distinct=2 shared_arc_zst=2 distinct=2 reentrant=true null=true drops_exact=true ordinary_pointer=true")?;
    balanced(&text, "ALLOC panic-boundary counts")?;
    let text = proof.run("service-disposal", Command::new(host).arg("--service-disposal"), None)?;
    require(
        &text,
        "PASS service disposal normal=true constructor_panic_cleanup=true mutation_poison=true poisoned_disposal=true destructor_panic_consumes=true stale_rejected=true fresh_recovery=true finally=true",
    )?;
    balanced(&text, "ALLOC service-disposal counts")?;
    let text = proof.run("generated-service-lifecycle", Command::new(host).arg("--generated-service-lifecycle"), None)?;
    require(
        &text,
        "PASS generated service lifecycle constructor_cleanup=true busy_rejection=true normal_close_free=true local_closed_call=true method_poison=true close_panic_consumed=true destructor_exception_preserved=true fresh_recovery=true",
    )?;
    balanced(&text, "ALLOC generated-service-lifecycle counts")?;
    proof.run("panic-boundary-control-text", Command::new(host).arg("--panic-boundary-control-text"), Some((Some(2), "panic boundary diagnostic text")))?;
    proof.run("panic-boundary-control-finally", Command::new(host).arg("--panic-boundary-control-finally"), Some((Some(2), "panic boundary finally")))?;
    proof.run("panic-boundary-control-status", Command::new(host).arg("--panic-boundary-control-status"), Some((Some(2), "panic boundary diagnostic status/lengths")))?;
    proof.run("panic-boundary-control-payload", Command::new(host).arg("--panic-boundary-control-payload"), Some((Some(2), "panic boundary Rust payload cleanup")))?;
    proof.run(
        "panic-boundary-control-forwarding",
        Command::new(host).arg("--panic-boundary-control-forwarding"),
        Some((Some(2), "panic boundary forwarded argument order")),
    )?;
    proof.run(
        "panic-boundary-control-unit-forwarding",
        Command::new(host).arg("--panic-boundary-control-unit-forwarding"),
        Some((Some(2), "unit panic boundary forwarded argument order")),
    )?;
    proof.run(
        "panic-boundary-control-u32-forwarding",
        Command::new(host).arg("--panic-boundary-control-u32-forwarding"),
        Some((Some(2), "u32 forwarding preserves 2147483648 as unsigned")),
    )?;
    proof.run(
        "panic-boundary-control-scalar-u64-forwarding",
        Command::new(host).arg("--panic-boundary-control-scalar-u64-forwarding"),
        Some((Some(2), "scalar u64 forwarding preserves high-bit value")),
    )?;
    proof.run(
        "generated-service-lifecycle-control-token-reset",
        Command::new(host).arg("--generated-service-lifecycle-control-token-reset"),
        Some((Some(2), "Raw assertion failed: generated-token-reset")),
    )?;
    proof.run(
        "generated-service-lifecycle-control-destructor-preservation",
        Command::new(host).arg("--generated-service-lifecycle-control-destructor-preservation"),
        Some((Some(2), "Raw assertion failed: destructor-exception-preservation")),
    )?;
    proof.run(
        "service-disposal-control-reuse",
        Command::new(host).arg("--service-disposal-control-reuse"),
        Some((Some(2), "Raw assertion failed: service stale token rejection control")),
    )?;
    proof.run(
        "service-disposal-control-drop",
        Command::new(host).arg("--service-disposal-control-drop"),
        Some((Some(2), "Raw assertion failed: service destructor field cleanup control")),
    )?;
    Ok(())
}
