//! `RecordTick`: at root, the current-tick actor reads the clock and pushes its tick to the
//! window's observations actor, which appends it if a sampling interval has passed.
//!
//! Each observation moves the recorded tick by at most [`MAX_TICK_DELTA`], and the clamped tick
//! is what the next observation is measured from, so a manipulated price moves the average only
//! for as long as it is held.

use lee_core::{
    account::Actor,
    program::{ReceiveInput, Response},
};
use program_revert::{require, UnwrapOrRevert as _, ARITHMETIC, INVALID_INPUT};
use twap_oracle_core::{
    event::{OracleEvent as _, Recorded},
    CurrentTickState, Internal, ObservationEntry, OracleState, Pending, PriceObservations,
    MAX_TICK_DELTA,
};

use crate::{
    assert_root, capacity, clock::read_clock, current_tick_state, drop_future_entries,
    min_interval, newest_index, observations_actor, observations_state, reanchored, write, Dropped,
};

/// What [`append`] did to the buffer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Appended {
    /// The entries dated after `now` that were dropped, if any.
    pub(crate) dropped: Option<Dropped>,
    /// The clamped tick recorded at `now`, if a sampling interval had passed.
    pub(crate) recorded: Option<i32>,
}

/// At the current-tick actor, as the root message.
pub(crate) fn record_tick(input: &ReceiveInput, window_duration: u64) -> Response {
    assert_root(input, "RecordTick");
    read_clock(
        current_tick_state(input),
        Pending::RecordTick { window_duration },
    )
}

/// After the clock's reply.
pub(crate) fn finish(
    input: &ReceiveInput,
    state: CurrentTickState,
    window_duration: u64,
    now: u64,
) -> Response {
    let tick = state.tick;
    write(OracleState::CurrentTick(state)).send_sync(
        observations_actor(input, window_duration),
        &Internal::SampleTick { tick, now },
    )
}

/// At the observations actor, from its current-tick actor. Entries dated after `now` are
/// dropped, with a [`Reanchored`](twap_oracle_core::event::Reanchored) event, even below the
/// sampling interval. Otherwise nothing changes below the interval; every record after the first in
/// a block lands here.
pub(crate) fn sample_tick(input: &ReceiveInput, from: Actor, tick: i32, now: u64) -> Response {
    let mut observations = observations_state(input);
    require!(
        INVALID_INPUT,
        from.account_id == observations.current_tick,
        "sender is not this window's current-tick actor"
    );
    let Appended { dropped, recorded } = append(&mut observations, tick, now);
    if dropped.is_none() && recorded.is_none() {
        return Response::keep_state();
    }
    let mut events = Vec::new();
    if let Some(dropped) = dropped {
        events.push(reanchored(
            input,
            observations.window_duration,
            now,
            dropped,
        ));
    }
    if let Some(recorded) = recorded {
        let event = Recorded {
            price_observations: input.receiver.account_id,
            window_duration: observations.window_duration,
            timestamp: now,
            tick: recorded,
        };
        events.push(event.to_program_event());
    }
    events.into_iter().fold(
        write(OracleState::PriceObservations(observations)),
        Response::event,
    )
}

/// Appends `(now, cumulative + clamped_tick × elapsed)` once a sampling interval has passed
/// since the newest entry. Entries dated after `now` are dropped first, so a clock that steps
/// back never stalls the feed.
///
/// A lone entry more than a window old is replaced by `(now, 0)` instead: one tick over a gap
/// that long would outweigh every later sample until the buffer wraps. This is the case after a
/// restart at a clock far behind, or a buffer first recorded long after its creation. With one
/// entry there is no average, so a publish waits for the next sample.
pub(crate) fn append(observations: &mut PriceObservations, tick: i32, now: u64) -> Appended {
    let dropped = drop_future_entries(observations, now);
    let newest = observations
        .entries
        .get(newest_index(observations))
        .expect("newest index is within bounds");
    let elapsed_ms = now.saturating_sub(newest.timestamp);
    if elapsed_ms < min_interval(observations.window_duration) {
        return Appended {
            dropped,
            recorded: None,
        };
    }

    // Integrate the clamped tick itself (not the delta), so a constant tick still accumulates.
    let delta = tick.saturating_sub(observations.last_recorded_tick);
    let clamped_tick = observations
        .last_recorded_tick
        .saturating_add(delta.clamp(-MAX_TICK_DELTA, MAX_TICK_DELTA));
    observations.last_recorded_tick = clamped_tick;
    let recorded = Appended {
        dropped,
        recorded: Some(clamped_tick),
    };

    if observations.total_entries == 1 && elapsed_ms > observations.window_duration {
        // A single entry sits in slot 0, and the next write goes to slot 1.
        *observations
            .entries
            .first_mut()
            .expect("capacity is non-zero") = ObservationEntry {
            timestamp: now,
            tick_cumulative: 0,
        };
        return recorded;
    }
    let elapsed_ms =
        i64::try_from(elapsed_ms).unwrap_or_revert(ARITHMETIC, "elapsed_ms fits in i64");
    let tick_cumulative = i64::from(clamped_tick)
        .checked_mul(elapsed_ms)
        .and_then(|product| newest.tick_cumulative.checked_add(product))
        .unwrap_or_revert(ARITHMETIC, "tick_cumulative fits in i64");

    let write_index = usize::try_from(observations.write_index).expect("write_index fits in usize");
    *observations
        .entries
        .get_mut(write_index)
        .expect("write_index is within bounds") = ObservationEntry {
        timestamp: now,
        tick_cumulative,
    };
    let next_index = write_index
        .checked_add(1)
        .expect("write_index + 1 fits in usize")
        .checked_rem(capacity())
        .expect("capacity is non-zero");
    observations.write_index = u32::try_from(next_index).expect("write_index fits in u32");
    observations.total_entries = observations
        .total_entries
        .checked_add(1)
        .unwrap_or_revert(ARITHMETIC, "total_entries does not overflow");
    recorded
}

#[cfg(test)]
mod tests {
    mod record_tick {
        use crate::test_utils::*;

        fn message() -> Message {
            Message::RecordTick {
                window_duration: WINDOW,
            }
        }

        fn parked() -> Option<Pending> {
            Some(Pending::RecordTick {
                window_duration: WINDOW,
            })
        }

        #[test]
        fn anyone_at_root_parks_the_record_and_reads_the_clock() {
            let response = run(
                current_tick_id(),
                None,
                false,
                Some(&current_tick(5, 0, None)),
                &message(),
            );
            assert_eq!(response, reads_clock(&current_tick(5, 0, parked())));
        }

        #[test]
        #[should_panic(expected = "RecordTick must be the transaction's root message")]
        fn a_program_cannot_record() {
            let pre = current_tick(5, 0, None);
            let _ = run(
                current_tick_id(),
                Some(outsider(POOL)),
                false,
                Some(&pre),
                &message(),
            );
        }

        #[test]
        #[should_panic(expected = "RecordTick must be the transaction's root message")]
        fn not_even_the_source_can_record_from_a_program() {
            let pre = current_tick(5, 0, None);
            let _ = run(
                current_tick_id(),
                Some(pool()),
                false,
                Some(&pre),
                &message(),
            );
        }

        #[test]
        #[should_panic(expected = "receiver is not a current-tick actor")]
        fn recording_at_the_observations_actor_panics() {
            let pre = observations_at(&[(1_000, 0)], 0);
            let _ = run(observations_id(), None, false, Some(&pre), &message());
        }

        #[test]
        #[should_panic(expected = "receiver is not a current-tick actor")]
        fn recording_at_an_empty_actor_panics() {
            let _ = run(current_tick_id(), None, false, None, &message());
        }

        #[test]
        fn the_reply_pushes_the_tick_to_the_observations_actor() {
            let response = clock_reply(current_tick_id(), &current_tick(-42, 0, parked()), 7_000);
            assert_eq!(
                response,
                write(&current_tick(-42, 0, None)).send_sync(
                    oracle(observations_id()),
                    &Internal::SampleTick {
                        tick: -42,
                        now: 7_000
                    }
                )
            );
        }
    }

    mod sample_tick {
        use crate::test_utils::*;

        fn sample_tick(pre: &OracleState, tick: i32, now: u64) -> Response {
            run(
                observations_id(),
                Some(oracle(current_tick_id())),
                false,
                Some(pre),
                &Internal::SampleTick { tick, now },
            )
        }

        #[test]
        fn an_entry_is_appended_and_announced() {
            let response = sample_tick(&observations_at(&[(1_000, 0)], 0), 100, 3_000);
            let expected = write(&observations_at(&[(1_000, 0), (3_000, 200_000)], 100)).event(
                Recorded {
                    price_observations: observations_id(),
                    window_duration: WINDOW,
                    timestamp: 3_000,
                    tick: 100,
                }
                .to_program_event(),
            );
            assert_eq!(response, expected);
        }

        #[test]
        fn below_the_sampling_interval_nothing_changes() {
            let pre = observations_at(&[(1_000, 0)], 0);
            assert_eq!(sample_tick(&pre, 100, 1_999), Response::keep_state());
        }

        #[test]
        fn a_future_entry_is_dropped_and_the_record_lands_at_now() {
            let pre = observations_at(&[(1_000, 0), (u64::MAX, 7)], 0);
            let response = sample_tick(&pre, 100, 3_000);
            let expected = write(&observations_at(&[(1_000, 0), (3_000, 200_000)], 100))
                .event(reanchored_event(3_000, 1, 1))
                .event(
                    Recorded {
                        price_observations: observations_id(),
                        window_duration: WINDOW,
                        timestamp: 3_000,
                        tick: 100,
                    }
                    .to_program_event(),
                );
            assert_eq!(response, expected);
        }

        #[test]
        fn a_re_anchor_below_the_sampling_interval_is_written_with_its_event_alone() {
            let pre = observations_at(&[(1_000, 0), (u64::MAX, 7)], 0);
            assert_eq!(
                sample_tick(&pre, 100, 1_500),
                write(&observations_at(&[(1_000, 0)], 0)).event(reanchored_event(1_500, 1, 1))
            );
        }

        #[test]
        #[should_panic(expected = "sender is not this window's current-tick actor")]
        fn another_current_tick_actor_cannot_inject_a_tick() {
            let _ = run(
                observations_id(),
                Some(oracle(KEY)),
                false,
                Some(&observations_at(&[(1_000, 0)], 0)),
                &Internal::SampleTick {
                    tick: 100,
                    now: 3_000,
                },
            );
        }

        #[test]
        #[should_panic(expected = "oracle message must decode")]
        fn an_outsider_cannot_send_an_observation() {
            let _ = run(
                observations_id(),
                Some(outsider(current_tick_id())),
                false,
                Some(&observations_at(&[(1_000, 0)], 0)),
                &Internal::SampleTick {
                    tick: 100,
                    now: 3_000,
                },
            );
        }

        #[test]
        #[should_panic(expected = "receiver is not an observations actor")]
        fn an_observation_at_a_price_actor_panics() {
            let _ = run(
                price_id(),
                Some(oracle(current_tick_id())),
                false,
                Some(&price(ONE, 1_000)),
                &Internal::SampleTick {
                    tick: 100,
                    now: 3_000,
                },
            );
        }

        #[test]
        #[should_panic(expected = "receiver is not an observations actor")]
        fn an_observation_at_an_empty_actor_panics() {
            let _ = run(
                observations_id(),
                Some(oracle(current_tick_id())),
                false,
                None,
                &Internal::SampleTick {
                    tick: 100,
                    now: 3_000,
                },
            );
        }
    }

    mod append {
        use crate::{
            record_tick::{append, Appended},
            test_utils::*,
            Dropped,
        };

        const UNCHANGED: Appended = Appended {
            dropped: None,
            recorded: None,
        };

        fn recorded(tick: i32) -> Appended {
            Appended {
                dropped: None,
                recorded: Some(tick),
            }
        }

        /// `dropped` entries dropped and `kept` left, then `recorded`.
        fn dropped(dropped: u64, kept: u64, recorded: Option<i32>) -> Appended {
            Appended {
                dropped: Some(Dropped { dropped, kept }),
                recorded,
            }
        }

        fn newest(observations: &PriceObservations) -> ObservationEntry {
            observations.entries[crate::newest_index(observations)].clone()
        }

        #[test]
        fn the_cumulative_advances_by_tick_times_elapsed() {
            let mut observations = buffer(&[(1_000, 0)], 0);
            assert_eq!(append(&mut observations, 100, 3_000), recorded(100));
            assert_eq!(
                newest(&observations),
                ObservationEntry {
                    timestamp: 3_000,
                    tick_cumulative: 200_000
                }
            );
        }

        #[test]
        fn the_cumulative_advances_from_a_non_zero_base() {
            let mut observations = buffer(&[(1_000, 0), (2_000, 50_000)], 50);
            append(&mut observations, 60, 4_000);
            assert_eq!(newest(&observations).tick_cumulative, 50_000 + 60 * 2_000);
        }

        #[test]
        fn a_negative_tick_decrements_the_cumulative() {
            let mut observations = buffer(&[(1_000, 0)], 0);
            append(&mut observations, -100, 2_000);
            assert_eq!(newest(&observations).tick_cumulative, -100_000);
        }

        #[test]
        fn a_constant_non_zero_tick_still_accumulates() {
            let mut observations = buffer(&[(1_000, 0)], 50);
            append(&mut observations, 50, 2_000);
            append(&mut observations, 50, 3_000);
            assert_eq!(newest(&observations).tick_cumulative, 100_000);
        }

        #[test]
        fn the_write_index_and_total_advance() {
            let mut observations = buffer(&[(1_000, 0)], 0);
            append(&mut observations, 0, 2_000);
            assert_eq!(observations.write_index, 2);
            assert_eq!(observations.total_entries, 2);
        }

        #[test]
        fn the_write_index_wraps_at_capacity_and_reads_the_last_slot() {
            let capacity = usize::try_from(OBSERVATIONS_CAPACITY).unwrap();
            let entries: Vec<(u64, i64)> = (0..capacity)
                .map(|i| (1_000 * (u64::try_from(i).unwrap() + 1), 0))
                .collect();
            let mut observations = buffer(&entries, 0);
            assert_eq!(
                observations.write_index, 0,
                "a full buffer writes slot 0 next"
            );
            let last = entries.last().unwrap().0;
            assert_eq!(append(&mut observations, 7, last + 1_000), recorded(7));
            assert_eq!(observations.write_index, 1);
            assert_eq!(
                observations.entries[0],
                ObservationEntry {
                    timestamp: last + 1_000,
                    tick_cumulative: 7_000
                },
                "measured from the newest entry in the last slot"
            );
        }

        #[test]
        fn exactly_one_interval_is_enough() {
            let mut observations = buffer(&[(1_000, 0)], 0);
            assert_eq!(
                append(&mut observations, 1, 1_000 + MIN_INTERVAL),
                recorded(1)
            );
        }

        #[test]
        fn below_the_interval_nothing_is_written() {
            let mut observations = buffer(&[(1_000, 0)], 0);
            let before = observations.clone();
            assert_eq!(
                append(&mut observations, 5_000, 1_000 + MIN_INTERVAL - 1),
                UNCHANGED
            );
            assert_eq!(observations, before, "last_recorded_tick unchanged too");
        }

        #[test]
        fn the_interval_is_floored_to_one_ms() {
            let mut observations = buffer(&[(1_000, 0)], 0);
            observations.window_duration = 1;
            assert_eq!(
                append(&mut observations, 1, 1_000),
                UNCHANGED,
                "same timestamp"
            );
            assert_eq!(append(&mut observations, 1, 1_001), recorded(1));
        }

        #[test]
        fn a_small_delta_passes_through() {
            let mut observations = buffer(&[(1_000, 0)], 100);
            assert_eq!(append(&mut observations, 150, 2_000), recorded(150));
        }

        #[test]
        fn a_delta_of_exactly_max_tick_delta_passes_through() {
            let mut observations = buffer(&[(1_000, 0)], 0);
            assert_eq!(
                append(&mut observations, MAX_TICK_DELTA, 2_000),
                recorded(MAX_TICK_DELTA)
            );
        }

        #[test]
        fn large_deltas_are_clamped_both_ways() {
            let mut up = buffer(&[(1_000, 0)], 100);
            assert_eq!(
                append(&mut up, 100_000, 2_000),
                recorded(100 + MAX_TICK_DELTA)
            );
            assert_eq!(up.last_recorded_tick, 100 + MAX_TICK_DELTA);
            assert_eq!(
                newest(&up).tick_cumulative,
                i64::from(100 + MAX_TICK_DELTA) * 1_000,
                "integrates the baseline plus the clamped delta"
            );

            let mut down = buffer(&[(1_000, 0)], -100);
            assert_eq!(
                append(&mut down, -100_000, 2_000),
                recorded(-100 - MAX_TICK_DELTA)
            );
        }

        #[test]
        fn manipulate_then_revert_is_bounded_by_max_tick_delta() {
            let mut observations = buffer(&[(1_000, 0)], 0);
            assert_eq!(
                append(&mut observations, 500_000, 2_000),
                recorded(MAX_TICK_DELTA)
            );
            assert_eq!(append(&mut observations, 0, 3_000), recorded(0));
            assert_eq!(
                newest(&observations).tick_cumulative,
                i64::from(MAX_TICK_DELTA) * 1_000,
                "one interval at MAX_TICK_DELTA, then back to 0"
            );
        }

        #[test]
        fn a_clock_at_the_newest_entry_drops_nothing() {
            let mut observations = buffer(&[(1_000, 0), (2_000, 0)], 0);
            let before = observations.clone();
            assert_eq!(append(&mut observations, 5, 2_000), UNCHANGED);
            assert_eq!(observations, before);
        }

        #[test]
        fn a_future_entry_is_dropped_and_the_record_lands_at_now() {
            let mut observations = buffer(&[(1_000, 0), (2_000, 0), (u64::MAX, 9)], 0);
            assert_eq!(append(&mut observations, 5, 3_000), dropped(1, 2, Some(5)));
            assert_eq!(
                observations,
                buffer(&[(1_000, 0), (2_000, 0), (3_000, 5_000)], 5)
            );
        }

        #[test]
        fn every_entry_after_now_is_dropped() {
            let mut observations = buffer(&[(1_000, 0), (2_000, 0), (10_000, 1), (20_000, 2)], 0);
            assert_eq!(append(&mut observations, 5, 3_000), dropped(2, 2, Some(5)));
            assert_eq!(
                observations,
                buffer(&[(1_000, 0), (2_000, 0), (3_000, 5_000)], 5)
            );
        }

        #[test]
        fn below_the_interval_the_re_anchor_alone_is_reported() {
            let mut observations = buffer(&[(1_000, 0), (2_000, 3_000)], 3);
            observations.entries[2] = ObservationEntry {
                timestamp: u64::MAX,
                tick_cumulative: 9,
            };
            observations.write_index = 3;
            observations.total_entries = 3;
            assert_eq!(append(&mut observations, 5, 2_500), dropped(1, 2, None));
            assert_eq!(
                observations,
                buffer(&[(1_000, 0), (2_000, 3_000)], 3),
                "dropped slot cleared"
            );
        }

        #[test]
        fn the_tick_between_the_last_two_kept_entries_is_recovered() {
            // Tick 3 over [1000, 2000]; the dropped entry recorded 50.
            let mut observations = buffer(&[(1_000, 0), (2_000, 3_000), (u64::MAX, 9)], 50);
            assert_eq!(
                append(&mut observations, 50, 3_000),
                dropped(1, 2, Some(50))
            );
            assert_eq!(
                observations,
                buffer(&[(1_000, 0), (2_000, 3_000), (3_000, 53_000)], 50),
                "tick 3 is the base of the clamp, and the record integrates tick 50"
            );

            let mut negative = buffer(&[(1_000, 0), (3_000, -14_000), (u64::MAX, 9)], 50);
            assert_eq!(append(&mut negative, 0, 3_500), dropped(1, 2, None));
            assert_eq!(negative.last_recorded_tick, -7);
        }

        #[test]
        fn a_single_kept_entry_keeps_the_last_recorded_tick() {
            let mut observations = buffer(&[(1_000, 0), (u64::MAX, 9)], 42);
            assert_eq!(append(&mut observations, 42, 1_500), dropped(1, 1, None));
            assert_eq!(observations, buffer(&[(1_000, 0)], 42));
        }

        #[test]
        fn a_lone_entry_older_than_the_window_is_replaced() {
            let now = 1_000 + WINDOW + 1;
            let mut observations = buffer(&[(1_000, 0)], 0);
            assert_eq!(append(&mut observations, 5, now), recorded(5));
            assert_eq!(observations, buffer(&[(now, 0)], 5));
            assert_eq!(crate::publish_price::twap(&observations, 5, now, now), None);

            let mut at_the_window = buffer(&[(1_000, 0)], 0);
            assert_eq!(append(&mut at_the_window, 5, 1_000 + WINDOW), recorded(5));
            assert_eq!(
                at_the_window.total_entries, 2,
                "a gap of one window is recorded"
            );
        }

        #[test]
        fn a_restart_far_behind_the_clock_waits_for_a_second_sample() {
            let mut observations = buffer(&[(10_000, 0), (20_000, 7)], 0);
            assert_eq!(append(&mut observations, 5, 3_000), dropped(2, 1, None));
            let back = 3_000 + 10 * WINDOW;
            assert_eq!(append(&mut observations, 5, back), recorded(5));
            assert_eq!(observations, buffer(&[(back, 0)], 5));
            assert_eq!(append(&mut observations, 7, back + 1_000), recorded(7));
            assert_eq!(
                crate::publish_price::twap(&observations, 7, 0, back + 1_000),
                Some(7),
                "the average spans only the samples after the restart"
            );
        }

        #[test]
        fn a_buffer_entirely_after_now_restarts_at_now() {
            let mut observations = buffer(&[(10_000, 0), (20_000, 7)], 42);
            assert_eq!(append(&mut observations, 5, 3_000), dropped(2, 1, None));
            assert_eq!(observations, buffer(&[(3_000, 0)], 42));
        }

        #[test]
        fn a_wrapped_buffer_is_compacted_oldest_first() {
            let capacity = u64::from(OBSERVATIONS_CAPACITY);
            // Slots 1.. hold 2_000.., slot 0 the newest: a future entry written after a wrap.
            let entries: Vec<(u64, i64)> = (0..capacity).map(|i| (1_000 * (i + 1), 0)).collect();
            let mut observations = buffer(&entries, 0);
            observations.entries[0] = ObservationEntry {
                timestamp: u64::MAX,
                tick_cumulative: 9,
            };
            observations.write_index = 1;
            observations.total_entries = capacity + 1;

            let newest_kept = 1_000 * capacity;
            assert_eq!(
                append(&mut observations, 0, newest_kept + 1_000),
                dropped(1, capacity - 1, Some(0))
            );
            let mut kept: Vec<(u64, i64)> = entries.into_iter().skip(1).collect();
            kept.push((newest_kept + 1_000, 0));
            assert_eq!(observations, buffer(&kept, 0));
            assert_eq!(observations.total_entries, capacity);
            assert_eq!(observations.write_index, 0, "full again: slot 0 is next");
        }

        #[test]
        fn the_twap_after_a_wrapped_re_anchor_spans_the_kept_entries() {
            let capacity = u64::from(OBSERVATIONS_CAPACITY);
            let entries: Vec<(u64, i64)> = (0..capacity)
                .map(|i| (1_000 * (i + 1), 10 * 1_000 * i64::try_from(i).unwrap()))
                .collect();
            let mut observations = buffer(&entries, 10);
            observations.entries[0] = ObservationEntry {
                timestamp: u64::MAX,
                tick_cumulative: i64::MAX,
            };
            observations.write_index = 1;
            observations.total_entries = capacity + 1;

            let now = 1_000 * capacity + 500;
            assert_eq!(
                append(&mut observations, 10, now),
                dropped(1, capacity - 1, None)
            );
            assert_eq!(
                crate::publish_price::twap(&observations, 10, 0, now),
                Some(10),
                "slot 0 is the oldest kept entry, not the dropped one"
            );
        }
    }
}
