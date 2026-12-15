Phase 3 scenario fixtures

Run `python3 tests/fixtures/gestures/generate.py` from the repository to regenerate match32, stress8 and the four synthetic drift traces.

The Z sample was captured through the headless recording UI by s_shape_1_record. It is runner-generated data, not an owner trace. The other encoded shapes are synthetic closed loops; their similar geometry deliberately stresses the complete matching set without confusing the open Z target.

The drift traces are a Python port of fingershape_synth's bounded wandering-heading palm drift, using floating-point trigonometry rather than its integer table. They are explicitly synthetic. Owner J/K traces and legacy device-drag captures were not supplied, so s_shape_9_traces does not claim that acceptance coverage.

The small onefinger, three, tap-undo and actions folders exercise textual bindings through the same # copy directives as the Makefile.

The shapes in match32 and stress8 are format 1 lines made without the record checks. Since issue #534 a closed shape and an open one are never compared, so a Z drawn there is matched against the Z alone and a loop against the loops (test_gesturemap's fixture_shapes_under_the_new_rules prints each shape's turn, closure and cap).

format2/gestures.ini holds format 2 shape lines (issue #534) for s_shape_12_format2: a V for Undo with its slip distance, a Z for Redo in format 1, and a format 2 line for Pages whose SLIP is out of range, which is refused. test_gesturemap's format2_fixture_is_current holds the file to what the encoder writes; `GRIMOIRE_WRITE_FIXTURES=1 cargo test --test test_gesturemap` writes it again.
