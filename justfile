# Build the binary
build:
    cargo build

# Build release binary
release:
    cargo build --release

# Run a .stbl file
run file:
    cargo run --quiet -- {{file}}

# Run with TUI arena visualizer
tui file:
    cargo run --quiet -- --tui {{file}}

# Start the REPL
repl:
    cargo run --quiet -- --repl

# Run all check files
check:
    #!/usr/bin/env bash
    failed=0
    for f in examples/checks/*.stbl; do
        if cargo run --quiet -- "$f" > /dev/null 2>&1; then
            echo "PASS: $(basename $f)"
        else
            echo "FAIL: $(basename $f)"
            cargo run --quiet -- "$f" 2>&1 | tail -1
            failed=$((failed+1))
        fi
    done
    echo ""
    if [ $failed -gt 0 ]; then
        echo "$failed check(s) failed"
        exit 1
    else
        echo "All checks passed"
    fi

# Run the Game of Life demo in TUI
demo:
    cargo run --quiet -- --tui examples/gol.stbl
