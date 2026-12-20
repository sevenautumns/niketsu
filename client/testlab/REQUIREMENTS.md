# What niketsu has to do, and which test proves it

One row is one behaviour, in a user's words or the room's, with the level it
is proven at and the tests that prove it. A behaviour is proven once, at the
lowest level that can see it; a second level only where it adds what the
first cannot (the follower's side, a real connection, a real browser). A
test that would say a row again, check that a wrapper wraps, or walk one
rule through a second door is not written.

## The levels, and where a new test goes

| Level | What it is | Where |
|---|---|---|
| *rule* | a value test beside the code: the room's rules as plain values, `now` handed in | `#[cfg(test)]` in the module |
| *dance* | several whole cores, a network in memory, time that the test moves | `client/core/tests/dance` |
| *wire·mem* | one role of the communicator alone, on libp2p's memory transport | the communicator's unit tests |
| *wire* | libp2p on loopback: all of niketsu, a real relay and peers (`Net::loopback()`); or one transport alone | `client/testlab/tests/wire`; the transport's own `tests/wire` (`client/webrtc`, `relay`) |
| *lab* | homes behind NATs and links that are slow or lose packets, in Linux namespaces (`Net::lab()`); run by `client/testlab/lab.sh`, here and in CI's job of its own (`.github/workflows/lab.yml`), not by nextest's default run nor by the coverage | `client/testlab/tests/lab` |
| *ui* | a front end without a window: iced's `iced_test`, the TUI's snapshots, the Compose screens on the JVM | each front end's tests |
| *script* | a real browser, the JVM, a phone: a script that `CLAUDE.md` names, with when it is due | the script |

A scenario that is to run on loopback and in the lab is a function of
`client/testlab/src/scenario.rs` that takes the homes its peers stand in.

**Proven by** names the test binary and the test, module paths cut to what
tells them apart. Binaries: `core` (niketsu-core's unit tests), `dance`,
`vocab` (`niketsu-core::vocabulary`), `comm` (niketsu-communicator's unit
tests), `wire` (`niketsu-testlab::wire`), `lab` (`niketsu-testlab::lab`),
`webrtc`, `webrtc::wire`, `relay`, `relay::wire`, `protocol`, `ffi`, `mpv`,
`iced`, `tui` (niketsu-ratatui), `kotlin` (`:ui:jvmTest`). A row with no
test is in the last section.

## J. Joining a room

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| J1 | The first user at the relay for a room hosts it, the next joins it, and both see the same users with the host marked | wire, dance, rule | `wire` two_peers_meet_in_a_room; `dance` everyone_is_shown_who_hosts_the_room; `relay` a_room_names_its_host_to_those_with_its_password; `core` room::the_user_list_marks_the_user_at_the_hosts_peer_and_nobody_else |
| J2 | A wrong password keeps a user out and they are told so, once; niketsu does not ask the relay again; nor a relay older than itself, which keeps no line, of which the user is told that it needs a newer niketsu | wire, rule | `wire` a_wrong_password_keeps_a_peer_out, a_peer_is_told_that_an_older_relay_needs_a_newer_niketsu; `comm` a_denied_room_is_not_asked_for_again, connecting_again_after_a_denial_makes_a_new_attempt, member::* (4); `relay` a_host_asking_for_its_room_with_another_password_is_denied |
| J3 | A relay that cannot be reached is named in what the user is told | rule | `comm` a_relay_that_cannot_be_reached_is_named |
| J4 | Failed attempts wait longer each time, up to a cap; a connection starts over | rule | `comm` backoff::* (3), a_connection_resets_the_backoff, a_failed_attempt_hands_on_its_backoff |
| J5 | A guest may ask the relay to meet the host of the room it was let into, and nobody else; the relay hands each only the address it sees the other at, of a family both have, and tells a guest at once when there is none, and when the host keeps no line, as an older one | rule, wire | `relay` a_guest_may_meet_the_host_of_the_room_it_was_let_into; `protocol` punch::two_peers_meet_in_a_family_they_have_in_common, only_an_address_of_quic_on_an_ip_is_where_quic_is, an_opening_nobody_asked_for_is_passed_on_to_nobody; `relay::wire` line::a_guest_meets_the_host_of_its_room_and_nobody_else, a_guest_is_told_that_a_host_without_a_line_is_older |
| J6 | A peer that hosts no room is given up on | wire·mem | `comm` client::the_client_gives_up_on_a_peer_that_hosts_no_room |
| J7 | A host that opens another room leaves the first | rule | `relay` a_host_opening_another_room_leaves_the_first |
| J8 | Why there is no room is shown until there may be one | dance, ui | `dance` why_there_is_no_room_is_shown_until_there_may_be_one; `kotlin` why there is no room stands above the form, that the room is lost stands over the video until there is one again |
| J9 | Joining saves the room and its password; the same room again saves nothing; a new relay is saved and the room joined through it; `--auto-connect` holds for the run and is not written | rule, ui | `core` ui::event::joining_*, a_new_relay_*, config::what_a_run_is_told_about_joining_*; `iced`/`tui`/`kotlin` the join form and the relay's fields |
| J10 | A user in no room selects, plays and seeks on their own; nothing is published | dance, rule | `dance` a_core_in_no_room_selects_plays_and_seeks_locally; `core` heartbeat::a_core_in_no_room_publishes_nothing |
| J11 | A user is shown the room they are in, and no host while in none | dance | `dance` a_user_is_shown_the_room_they_are_in, a_user_in_no_room_is_shown_no_host |
| J12 | The password is kept by the platform's password store, not in the config file; one in the file moves there once | rule, script | `core` config::file::* (7); `smoke.sh` ("secret" not in config.toml) |
| J13 | Who asks the relay for a room is answered at once, also the first after it started, and given no circuit | wire | `relay::wire` auth::a_peer_is_answered_at_once_and_given_no_circuit |

## R. The room's state: the host decides, everyone follows

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| R1 | A pause or a start by any user is the room's, for everyone, both ways | rule, dance, wire, script | `core` state::a_users_pause_and_start_are_the_rooms_and_set_their_readiness; `dance` pause_propagates_and_all_ready_auto_starts; `wire` playback_control_reaches_the_other_peer, a_browser_and_two_desktops_share_a_room; `smoke.sh`, `ffi/browser.sh`, `check.sh` |
| R2 | A selection loads the video on every peer, paused at its position | rule, dance, wire | `core` state::a_new_selection_starts_paused_at_its_position; `dance` selection_by_one_peer_loads_it_everywhere; `wire` playback_control_reaches_the_other_peer |
| R3 | A seek moves everyone; selecting the selected video is a seek; a seek into another video selects it | rule, dance, wire | `core` state::a_jump_sets_the_position_and_is_counted, selecting_the_selected_video_is_a_seek, a_seek_into_another_video_selects_it; `dance` a_seek_within_the_tolerance_reaches_every_peer; `wire` playback_control_reaches_the_other_peer |
| R4 | The room starts once everyone is ready and has the video loaded; an explicit start waits for nobody; a pause to fill the cache leaves readiness alone | rule, dance | `core` state::the_room_starts_once_everyone_is_ready_and_has_the_video_loaded, an_explicit_start_does_not_wait_for_anyone, a_cache_pause_*; `dance` the_room_does_not_start_until_everyone_has_loaded, a_client_readying_up_last_auto_starts_the_room |
| R5 | The speed is the room's; a joiner takes it; the tolerance grows with it; a speed no player plays at is not the room's | rule, dance | `core` offset::the_tolerance_scales_with_the_speed, state::a_speed_no_player_plays_at_is_not_the_rooms; `dance` host_speed_change_propagates_and_scales_the_tolerance, client_speed_change_survives_the_next_heartbeat, late_joiner_adopts_the_running_speed |
| R6 | A player that drifts is brought back: a small offset is left alone, a larger one costs one seek; a player that seeks is left to land; a host slow to seek does not drag the room back | rule, dance, wire | `core` offset::* (8); `dance` a_small_offset_is_tolerated_and_a_larger_one_costs_one_seek, a_player_that_seeks_is_left_to_land, a_host_player_slow_to_seek_does_not_drag_the_room_back; `wire` a_room_with_5000_episodes_keeps_working (a heartbeat brings bob back) |
| R7 | A client adds half the round trip to the host's position while playing; one spike moves nothing | rule, dance | `core` sync::half_the_round_trip_*, a_single_spike_*, a_sustained_change_*, no_samples_*; `dance` clients_compensate_the_host_position_for_the_network_delay |
| R8 | A state from before the host handled a user's own pause, seek, selection or playlist edit does not undo it | rule, dance | `core` sync::a_state_from_before_the_host_handled_an_intent_is_ignored, every_state_is_taken_*, an_unhandled_intent_never_expires; `dance` a_state_from_before_the_host_handled_a_pause_does_not_undo_it, a_state_older_than_a_seek_moves_nobody_back, a_selection_the_host_never_got_gives_way_to_the_rooms, a_playlist_edit_the_host_never_got_gives_way_to_the_rooms |
| R9 | What two clients do at once ends in the host's order; one client's intents arrive in the order sent | dance, wire·mem | `dance` two_clients_acting_at_once_end_in_the_hosts_order, one_clients_intents_reach_the_host_in_the_order_sent; `comm` client::the_client_joins_with_its_tag_and_its_intents_arrive_in_order |
| R10 | Whatever happens in whatever order, every peer ends with the host's state, and no message echoes for ever | dance | `dance` properties::any_dance_converges (and `Room::pump` in every scenario) |
| R11 | A user who joins late gets the room's playlist, video and position, also right after a seek or a seek into another video | dance, wire | `dance` late_joiner_gets_playlist_selection_and_position, late_joiner_right_after_a_seek_starts_there, a_seek_into_another_video_is_what_a_late_joiner_is_greeted_with, a_joiner_gets_the_playlist_from_the_greeting; `wire` a_room_with_5000_episodes_keeps_working (carol), a_late_joiner_streams_from_the_client_that_offers_the_video |
| R12 | The end of a video moves the room on once, also when two players reach it; the end of the last one unselects it | rule, dance | `core` state::a_video_that_ended_for_two_users_moves_the_room_on_once, the_end_of_the_last_video_unselects_it; `dance` file_end_advances_the_playlist_everywhere, two_peers_reaching_the_end_advance_the_playlist_once |
| R13 | When the host is gone, another user hosts: the room runs on, the new host has the position, knows who offers, and everyone is shown who hosts | dance, lab | `dance` a_new_host_keeps_the_room_running, a_new_host_is_the_position_authority, a_new_host_knows_who_offers_the_video, everyone_is_shown_the_new_host_of_the_room; `lab` a_client_hosts_when_the_hosts_line_goes_silent_and_the_host_joins_it_back (over the real relay, N19) |
| R14 | A member whose link failed joins again and follows the room with its playlist; a follower without its session plays on and rejoins; the host counts its intents anew | rule, dance, wire·mem | `core` state::a_user_that_joins_again_counts_anew; `dance` a_client_whose_message_failed_rejoins_and_follows_the_room, a_member_whose_message_failed_rejoins_with_the_rooms_playlist, a_follower_without_its_session_keeps_playing_and_rejoins_the_room, a_client_the_host_still_knows_counts_its_intents_anew; `comm` host::a_member_leaves_with_its_stream_and_not_with_one_it_replaced |
| R15 | A member that reads nothing holds up no one and is dropped | wire·mem | `comm` host::a_member_that_takes_nothing_holds_up_no_one_and_is_dropped |
| R16 | The host sends each member the room in order and outsiders nothing; a frame over the maximum is neither written nor read; a waiting state gives way to a newer one | wire·mem, rule | `comm` host::the_host_sends_each_member_the_room_in_order_and_outsiders_nothing, stream::* (5) |
| R17 | A peer of the version before reads the room's messages and the relay's answer, and an undo it cannot read is not sent to it | rule | `comm` messages::* (4); `protocol` tests::* (2) |
| R18 | The core hears of its connection before the host's first message; a client leaves a host that ends its stream | wire·mem | `comm` client::the_core_hears_of_the_connection_before_the_hosts_first_message, the_client_leaves_a_host_that_ends_its_stream |

## U. Users

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| U1 | The user list follows joins, ready changes and departures, each user by name and ready state | rule, dance | `core` room::the_user_list_* (5); `dance` the_user_list_follows_joins_ready_changes_and_departures |
| U2 | A joiner whose name is taken goes by a name the host gives; the name they chose stays saved; a rename into a taken name likewise | rule, dance | `core` state::a_free_name_is_kept_and_a_taken_one_is_suffixed, a_rename_to_a_taken_name_*, given_names_* (2), ui::event::a_name_the_room_gave_*, a_join_under_* (2), a_user_with_a_given_name_*; `dance` the_host_resolves_username_collisions |
| U3 | The host is marked on their row, and the mark moves with the room | rule, dance, ui | `core` present::user_rows_mark_the_user_and_the_host; `dance` everyone_is_shown_the_new_host_of_the_room; `iced` the_host_is_marked_on_their_row_and_the_mark_moves_with_the_room; `tui` pane_users (its snapshot of the users' pane, hosting) |

## L. The playlist

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| L1 | Added videos go after the selected one, at the end when nothing is selected, and a video is in the playlist once | rule, ui | `core` playlist::added_videos_* (3), placed_videos_* (2), a_video_is_in_the_playlist_once_however_often_it_is_added; `iced`/`tui`/`kotlin` where found, recent and saved videos land |
| L2 | Removing the playing video selects the one that took its place, also by an undo | rule, dance | `core` state::removing_the_selected_video_selects_its_successor, select_next_* (8), an_undo_that_removes_the_selected_video_selects_its_successor; `dance` removing_the_running_video_selects_its_successor |
| L3 | Videos are moved, turned around and removed by what they are, not by row | rule | `core` playlist::videos_* (4) |
| L4 | An edit is shown at once and the next one builds on it; an edit that changes nothing wakes nobody | rule, dance | `core` ui::event::an_edit_is_shown_before_the_host_answers_*, an_edit_that_changes_nothing_*; `dance` a_playlist_change_while_intents_are_pending_still_reaches_the_client |
| L5 | Any user undoes and redoes a change of the playlist for the room; the history outlives its host; a host without one is asked for no step | rule, dance, ui, script | `core` history::* (9), state::any_user_undoes_and_redoes_*, nothing_to_undo_*; `dance` an_undo_by_a_client_is_the_rooms_and_everyone_can_redo_it, the_history_of_the_playlist_outlives_its_host, a_host_that_keeps_no_history_is_asked_for_no_step; `iced` undo_and_redo_*, ctrl_z_*; `tui` u_undoes_*; `kotlin` a touch plays a video, and its changes are undone; `check.sh` (undo) |
| L6 | A fresh host takes up the room's saved playlist and says so in the chat; a new host of the same room does not | rule, dance, script | `core` storage::files::what_one_run_keeps_the_next_one_finds, playlist::file::* (3); `dance` a_fresh_host_restores_the_rooms_saved_playlist, a_fresh_host_tells_its_chat_what_it_restored, a_new_host_of_the_same_room_ignores_the_saved_playlist; `smoke.sh`, `ffi/browser.sh` (the saved playlist is found) |
| L7 | A new playlist goes to each member once, with the first state after the change, and a joiner gets it with its first | rule, wire·mem, dance | `comm` stream::the_playlist_goes_with_the_first_state_and_with_the_first_after_a_change, a_playlist_that_gave_way_goes_with_the_newer_state, host::a_member_gets_each_playlist_once; `dance` a_playlist_reaches_each_member_once, a_heartbeat_waits_behind_a_playlist_change |
| L8 | A playlist of 5,000 long names fits a message and the room keeps working with it | rule, wire | `comm` p2p::every_room_message_fits_with_a_playlist_of_5000_episodes; `wire` a_room_with_5000_episodes_keeps_working |
| L9 | A video is a URL with a host, or else a file by its own name, and only what mpv plays | rule | `core` playlist::a_url_with_a_host_is_a_url, a_name_with_a_scheme_but_no_host_is_a_file, an_ordinary_name_is_a_file, only_a_url_or_*, a_file_mpv_plays_*, updater::finds_only_what_mpv_plays_* |

## C. Chat

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| C1 | A chat line reaches every user once, its author included, whether the host, a client or a browser wrote it | wire, script | `wire` a_chat_line_reaches_everyone_once_whether_the_host_or_a_client_wrote_it, a_browser_and_two_desktops_share_a_room; `smoke.sh`, `ffi/browser.sh`, `check.sh` |
| C2 | What a user did is a line in everyone's chat, once, the actor's too | rule, dance | `core` present::what_a_user_did_is_muted_and_has_no_author, chat::a_line_says_whether_it_is_about_the_playback; `dance` every_peer_sees_an_action_line_once_the_actor_included |
| C3 | A line is in the name the room knows its author by | rule | `core` state::a_line_is_in_the_name_the_room_knows_its_user_by |
| C4 | The chat keeps its last lines, the oldest go first | rule | `core` ring_buffer::* (6) |

## S. Sharing and streaming a video

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| S1 | A user shares the playing video of their library; everyone sees the offer; stopping withdraws it for everyone | rule, dance, wire | `core` state::an_offer_counts_for_the_video_it_names, present::a_playing_video_of_the_library_can_be_shared_*; `dance` the_offer_follows_start_and_stop_of_sharing; `wire` stopping_the_share_withdraws_the_offer_for_everyone |
| S2 | A user without the file plays it from whoever shares it, host or client, desktop or browser: what their player reads is the file, byte for byte | rule, dance, wire, script | `core` stream::* (10), video_provider::* (3); `comm` file_share::* (2), host::a_chunk_request_is_answered_from_the_provide_route; `dance` a_peer_without_the_file_plays_it_once_it_has_a_source; `wire` shared_file_streams_to_a_peer_without_it, stream_ends_when_its_provider_leaves (from a client), a_browser_streams_a_desktops_file, a_desktop_streams_a_browsers_file; `smoke.sh` (Kotlin reads the stream; carol's mpv plays it) |
| S3 | A request while nobody shares asks nobody, and the user is told | rule, dance, wire | `core` present::a_video_nobody_else_shares_cannot_be_streamed; `dance` a_file_request_without_a_provider_asks_nobody; `wire` stopping_the_share_withdraws_the_offer_for_everyone (the only one that the user is told) |
| S4 | A new selection ends the stream of the old video quietly and leaves no stale offer | dance, wire | `dance` a_new_selection_ends_the_stream_of_the_old_video, a_new_selection_leaves_no_stale_offer; `wire` a_new_selection_ends_the_stream_quietly |
| S5 | When the provider leaves, the viewer's read fails instead of waiting, the viewer is told once, and the offer leaves with the user | rule, dance, wire | `core` stream::a_chunk_that_never_comes_fails_the_read, a_route_nobody_serves_fails_the_read; `dance` provider_loss_fails_the_viewers_stream, an_offer_leaves_with_its_user, a_refused_stream_fails; `wire` stream_ends_when_its_provider_leaves |
| S6 | A user who joins after a client began to share learns of the offer and streams from that client | dance, wire | `dance` a_late_joiner_learns_who_offers_the_video; `wire` a_late_joiner_streams_from_the_client_that_offers_the_video |
| S7 | Sharing is carried to the next video with auto share; the end of a video shares again or stops like a selection; a client who shares sees the next video at once | dance | `dance` auto_share_carries_the_share_to_the_next_selection, file_end_reshares_or_stops_like_a_manual_selection, a_client_who_shares_is_shown_the_next_video_at_once |
| S8 | Streaming is offered only while someone else shares what plays and the user does not have it | rule, ui | `core` present::a_video_can_be_streamed_*, a_video_in_the_library_is_not_streamed, nothing_can_be_streamed_*; `iced` streaming_is_offered_when_someone_shares_what_the_user_has_not; `kotlin` a video is streamed only while nothing of it is loaded |
| S9 | A file gone missing stops the share; a chunk past the end gives the tail | rule | `core` video_provider::* (3) |

## N. The network under the room

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| N1 | The relay introduces a guest to its host over the line each keeps to it, and the host the members of its room to each other over their streams: the other first opens its NAT, from QUIC's own socket with packets that die on the way, and then the asker dials, again after 1, 3 and 7 s; between two NATs the punch goes to the port the NAT opened, both ways. The relay carries nothing between two peers | rule, wire·mem, wire (a NAT played by a forwarder) | `protocol` punch::the_other_opens_its_nat_before_the_asker_hears_of_it, who_waits_for_a_peer_that_goes_is_told_and_an_old_introduction_is_forgotten, a_peer_is_held_to_a_burst_and_then_to_its_pace, every_message_of_the_line_fits_its_maximum, introducer::* (5); `comm` nat::the_socket_on_a_port_is_found_and_the_packets_come_from_it; `relay::wire` line::the_host_opens_its_nat_for_the_guest_before_the_guest_dials, a_frame_larger_than_a_message_ends_the_line; `wire` a_hole_punch_goes_to_the_port_a_nat_opened, shared_file_streams_to_a_peer_without_it (two members meet through their host) |
| N2 | A peer is linked from its first connection until its last ends; a second direct connection is closed once the first carries the room | rule, wire·mem | `comm` links::a_peer_is_linked_from_its_first_connection_until_its_last_closes, host::a_members_second_direct_connection_is_closed |
| N3 | A browser's offer and answer go as their fields, each within a maximum, through whoever introduces it, once each and in order, and open a connection | rule, wire | `protocol` punch::a_browser_is_met_over_webrtc, a_description_fits_within_its_maximums, an_offer_and_its_answer_are_passed_on_once_in_order; `webrtc` sdp::a_description_is_written_from_its_fields_as_it_was_read; `webrtc::wire` native::a_connection_opens_on_descriptions_sent_as_their_fields |
| N4 | Over WebRTC each side sends its checks before any arrive, so that a NAT lets the other's in | wire (the transport alone) | `webrtc::wire` checks::the_one_who_answers_sends_checks_before_any_arrive, the_one_who_offers_sends_checks_before_any_arrive |
| N5 | A WebRTC channel carries 10 MB whole both ways; one end sees the other go within 2 s; an attempt nobody answers ends in its time (`Config::open_timeout`, 10 s) and frees its sockets; a description that is not ours is refused | wire (the transport alone), rule | `webrtc::wire` native::ten_megabytes_arrive_whole_both_ways, the_other_end_sees_one_end_go, an_attempt_nobody_answers_ends_in_time_and_frees_its_sockets, a_description_that_is_not_ours_is_an_error; `webrtc` sdp::* (3), stream::* (2) |
| N6 | Chunks over a slow link leave pings quick; a far link is filled at its pace | wire (a link shaped on loopback), rule | `webrtc::wire` native::pings_stay_quick_while_chunks_cross_a_slow_link, chunks_cross_a_far_link_at_its_pace; `webrtc` unsent::* (5) |
| N7 | A peer learns from the relay where it is seen from outside, and offers that address; a server told later is asked from then on; one that does not answer holds up an offer briefly | wire, rule | `relay::wire` stun::a_peer_learns_from_the_relay_where_it_is_seen; `webrtc::wire` stun::* (4); `relay` stun::* (2), who_is_let_in_learns_where_stun_is_answered; `webrtc` native::stun::* (3) |
| N8 | A relay whose STUN or WebSocket port is taken runs without it | wire | `relay::wire` stun::a_taken_port_leaves_the_relay_without_stun, websocket::a_taken_port_leaves_the_relay_without_websockets |
| N9 | Without STUN a browser offers its own network's addresses, which is enough on one machine | wire | `wire` a_relay_that_tells_no_stun_server_leaves_a_browser_its_network |
| N10 | Two desktops make each other no WebRTC offer | wire | `wire` two_desktops_make_each_other_no_offer |
| N11 | What was sent before a connection ended survives a failed send | rule | `comm` messages_of_an_ended_connection_survive_a_failed_send |
| N12 | Two desktops, each behind a home NAT, meet in a room | lab | `lab` a_desktop_joins_a_desktops_room_across_two_home_nats |
| N13 | A browser joins a desktop's room across two home NATs: STUN's address, ICE through both | lab | `lab` a_browser_joins_a_desktops_room_across_two_home_nats |
| N14 | A browser joins over a slow link that loses packets, as a phone's on a train | lab | `lab` a_browser_joins_over_a_slow_link_that_loses_packets |
| N15 | Behind a symmetric NAT no direct connection to the host comes about: after the 20 s a guest waits for one, the user is told so and is in no room, and the host never sees them | lab | `lab` a_peer_behind_a_symmetric_nat_is_told_that_no_direct_connection_came_about |
| N16 | Two NATs in a row before each of two desktops: they meet in a room | lab | `lab` a_desktop_joins_a_desktops_room_across_two_nats_in_a_row_on_each_side |
| N17 | A room is joined and kept in step, a selection, a seek and a pause both ways, over a line that loses 5 % and jitters or loses 20 %, and through a relay 150 ms away | lab | `lab` a_room_is_joined_and_kept_in_step_over_a_line_that_loses_5_percent_and_jitters, a_room_is_joined_and_kept_in_step_over_a_line_that_loses_20_percent, a_room_is_joined_and_kept_in_step_through_a_far_relay |
| N18 | A client's line goes silent and comes back: the host sees them leave, they are told the room is lost, and are back in it by themselves, where the room went meanwhile | lab | `lab` a_client_whose_line_went_silent_is_back_in_the_room_once_it_returns |
| N19 | The host's line goes silent: the client is told the room is lost and hosts it with the video where it was, the host is told it lost the relay, and once back joins the client's room by itself | lab | `lab` a_client_hosts_when_the_hosts_line_goes_silent_and_the_host_joins_it_back |
| N20 | A client carried to another router, with a new address there, is told the room is lost and is back in it by itself, following it | lab | `lab` a_client_carried_to_another_home_is_back_in_the_room_by_itself |
| N21 | Two desktops in one home meet when they look for others by mDNS, and when only the client does, at an address the host listens on in the home, which the relay passes on, a few and private ones only, to a guest it sees at the host's own public address; without mDNS on either (as an iPhone without the right to) no direct connection comes about and the client is told so | rule, wire, lab | `protocol` punch::a_guest_behind_the_hosts_router_hears_where_it_listens_at_home; `relay::wire` line::the_host_opens_its_nat_for_the_guest_before_the_guest_dials; `lab` two_desktops_with_mdns_meet_in_one_home, a_client_with_mdns_meets_a_host_without_it_where_the_host_listens, two_desktops_without_mdns_in_one_home_are_told_that_no_direct_connection_came_about |
| N22 | A peer without the video plays it from another over a line of 4 Mbit/s and 40 ms that loses 1 %, byte for byte, while the room keeps in step and nobody loses it | lab | `lab` a_video_streams_byte_for_byte_over_a_slow_line_and_the_room_keeps_in_step |
| N23 | A guest meets its host from behind a router that remembers a packet that came to it unasked, some routers away, as the first packets that open the host's NAT die before they reach it; also over a line that loses and jitters, and where that router is the outer of two NATs in a row (G18) | lab | `lab` a_desktop_joins_from_behind_a_router_that_remembers_early_packets, a_desktop_joins_from_behind_a_router_that_remembers_over_a_line_that_loses_and_jitters, a_desktop_joins_from_behind_two_nats_in_a_row_the_outer_of_which_remembers |
| N24 | Two homes on IPv6 alone meet; a guest on IPv6 alone is told at once that it cannot reach a host on IPv4 alone (G10) | lab | `lab` a_desktop_joins_a_desktops_room_across_two_ipv6_routers, a_guest_on_ipv6_alone_is_told_at_once_that_it_cannot_reach_a_host_on_ipv4 |

The lab proves itself in five tests: `lab` homes_reach_the_relay_and_not_each_other
(what joins two homes got through their NATs by itself),
multicast_crosses_a_home (what discovery in a local network needs),
what_is_made_later_leaves_a_home_its_way_to_the_relay (a home or a device
made later cuts nobody off: the lab's bridges keep their addresses),
a_packet_with_a_short_ttl_dies_on_the_way_to_a_home_some_routers_away
(the routers between homes take from a packet's TTL) and
a_router_that_remembers_an_early_packet_gives_its_device_another_port
(`Nat::Remembering` does, a home's router does not); the last two have not
run yet. A scenario that relies on more of it shows that first, such as
that a symmetric NAT gives each destination another port.

## B. A browser in the room

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| B1 | A browser joins a desktop's room, a desktop a browser's, and two browsers meet | wire (native WebRTC in a browser's place), script | `wire` a_browser_joins_a_desktops_room, a_desktop_joins_a_browsers_room, two_browsers_meet; `ffi/browser.sh`, `check.sh` (a real Firefox joins two desktops) |
| B2 | A browser and desktops share chat and playback both ways, whoever hosts | wire, script | `wire` a_browser_and_two_desktops_share_a_room; `ffi/browser.sh`, `check.sh` |
| B3 | A browser is told that a host which speaks no WebRTC needs a newer niketsu | wire | `wire` a_browser_is_told_that_an_older_host_needs_a_newer_niketsu |
| B4 | A browser whose host's answer leads nowhere is told at once, not when the time it waits for its host is up | wire | `wire` a_browser_is_told_at_once_that_it_cannot_reach_the_host |
| B5 | A page reaches the relay over a WebSocket and is let in; who comes over one is a browser to the relay before identify says so | wire | `relay::wire` websocket::a_peer_over_a_websocket_is_let_into_a_room, line::a_guest_over_a_websocket_is_told_to_offer_before_it_says_what_it_is |
| B6 | The browser's half of the WebRTC transport meets the native half, offering and answering | script | `webrtc/browser.sh` |
| B7 | A page's library is the folders its user picked, without what is no video; a folder removed gives back its addresses; nothing is scanned before the first folder | rule, script | `ffi` videos::* (2); `ffi/browser.sh`, `check.sh` |
| B8 | A page keeps its config without the password and the folders, and the room's playlist, and starts again with them | script | `ffi/browser.sh` |
| B9 | What a platform cannot do is offered nowhere | rule, ui, script | `core` present::what_a_platform_cannot_do_is_not_offered; `kotlin` what a page cannot do is offered nowhere; `ffi/browser.sh`, `check.sh` |

## F. Library, settings and what is saved

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| F1 | A library folder added is scanned, one removed leaves at once, a file stays while any folder holds it, folders changed during a scan are all scanned again | rule, script | `core` file_database::folders::* (12), ui::event::new_library_folders_are_saved_and_scanned; `smoke.sh` (a library of `content://` URIs) |
| F2 | Settings are saved when changed and only then; restoring defaults keeps user, room and folders; a config that cannot be saved is an error in the chat | rule, ui | `core` ui::event::*, config::restoring_defaults_*; `iced`/`tui`/`kotlin` switches, theme, defaults |
| F3 | The library, the playlist and the saved playlists are searched; the best fit first; recently added videos are those of a time span, newest first | rule, ui | `core` fuzzy::* (4), present::recently_added_videos_are_those_of_the_time_span_newest_first, of_too_many_recently_added_videos_the_newest_are_left, a_video_without_a_time_or_from_the_future_is_not_recently_added; `iced`/`tui`/`kotlin` searches |
| F4 | Folders are offered as a path is typed, and browsed | rule, ui | `core` ui::folders::* (14); `iced` tab_fills_*, a_path_nothing_fits_lists_nothing; `tui` the same, and overlay_library_folders_* |

## I. What a user sees and does (the front ends)

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| I1 | Every word comes from core, and none of the words `DESIGN.md` §4 and §8 never say appears, in Rust or in the app's Kotlin | rule | `vocab` * (4); `core` action::* (7); `ffi` words::the_scene_of_the_screens_says_cores_words |
| I2 | Every action of the core set is offered in each front end, under a key of its table, no key twice | ui | `iced` shortcuts::* (18), the_window_offers_every_action_of_the_core_set; `tui` keymap::* (12) |
| I3 | The TUI's screens are as reviewed | ui | `tui` screen_*, pane_*, overlay_*, which write the snapshots |
| I4 | Each front end asks core for what a control means and keeps what was typed until it is used | ui | `iced` tests::*; `tui` view::tests::*, command::* (20); `kotlin` ScreensTest |
| I5 | Every tone reads on every ground of every theme | ui | `iced` styling::* (10); `tui` theme::* (5) |
| I6 | The app's screens fit a phone, sideways, a tablet and a small window; the video alone in full screen | ui (Gradle) | `kotlin` about 12 of ScreensTest |
| I7 | A clock, a count, a track and a time span read in words | rule | `core` present::* (about 15) |

## M. The player

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| M1 | A seek is the user's unless niketsu asked for it, as mpv reports it | rule | `mpv` seek::* (8); `mpv` probe::* (5, ignored, run by hand) |
| M2 | mpv plays a video from another peer's stream, follows the room and moves it; on Android it draws into a surface | script | `smoke.sh` (carol), `android.sh` |

## K. Platforms

| Id | Behaviour | Level | Proven by |
|---|---|---|---|
| K1 | The library and the bindings build for a browser | script | the two wasm `cargo check`s of `CLAUDE.md`; CI's build of `niketsu-web-zip` (its page builds `niketsu-ffi` for wasm32) |
| K2 | The Kotlin bindings work on a JVM and on Android | script | `smoke.sh`, `android.sh` |
| K3 | Clippy has nothing to say | script | `nix flake check` |

## What no test proves

| Id | Behaviour | The level that would prove it |
|---|---|---|
| G13 | A page reaches the relay through nginx's TLS at 443 (`wss`) | none planned; a check of the deployment |
| G14 | A real Firefox across a NAT | none: a browser of the testlab is native str0m |
| G15 | The desktop binary with real mpv in a room (`main.rs`, macOS threading) | none; by hand |
| G16 | A relay that restarts while a room is open | wire |
| G17 | An older client in a newer host's room, over the wire | rule only (R17); wire with a stand-in, if wanted |
| G19 | The punch through the line across real routers of homes and carriers: only the lab's have been tried, and its new scenarios have not run | by hand |
| G20 | A punch from Windows, where QUIC's socket is not looked for and libp2p opens the NAT with packets that arrive; from macOS and Android, where it is looked for under `/dev/fd` and `/proc/self/fd` | by hand |
