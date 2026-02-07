# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Concept

A toy scripting language where the core data model is built on **stable-index vectors (slotmaps)** instead of hash maps/dictionaries. The analogy: "everything in Python is a dictionary" → here, "everything is a slotmap." All values are accessed via opaque handles into generational arenas rather than string keys or direct pointers.

## Development Phases

- **Phase 1**: Concept exploration — write small snippets testing out language ideas, iterate on design
- **Phase 2**: Build a toy MVP interpreter that can run small examples and one interesting demo

## Architecture (to be updated as code is written)

This is a greenfield project. Architecture will be documented here as it emerges.
