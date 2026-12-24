This is a saved Package Store catalog for the offline scenario: it is copied to the
Grimoire data root, where the Store reads package-store/index.json and its cached assets.

The catalog carries each package's pins (`sha256`, `capabilities`: tools/store-pins.py) and is signed with the test
key, which only the test and simulator builds accept (index.json.sig: tests/sign_fixture.py). After any change to
index.json, pin and sign it again, or the Store will not use it:

    python3 -I tools/store-pins.py tests/fixtures/package-store/package-store/index.json \
      --root tests/fixtures/package-store/package-store/assets
    python3 -I tests/sign_fixture.py tests/fixtures/package-store/package-store/index.json

tests/fixtures/package-updates/package-store/index.json is signed the same way (tests/test_release_sig.py checks both).
