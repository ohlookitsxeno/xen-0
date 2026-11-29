# xen-0

xen-0 is a chess engine written entirely in rust (as an effort to learn rust too!). It uses the UCI protocol to interact and interface with GUIs and chess clients. 

You could play against it at https://lichess.org/@/xen-0! 

In it's current state it doesn't do too much out of the ordinary, here are some things I implemented:
- Commandline interface that handles the UCI standard for configuration, and gameplay. 
- Arbitrary FEN parsing and the needed move/board handling for UCI. 
- Simple bitboard representations of pieces, and direct legal move generation (not pseudo-legal). 
- Searching on a second thread with simple time/depth management (also handling UCI commands mid-search). 
- Support for pondering and infinite analysis with returned pondermoves and scores.
- Alpha-beta search with iterative deeping and quiescence, and (at the moment) simple evaluation.

My goal is to eventually train my own neural network based evaluation, which will be zero-knowledge, learning entirely from self-play against itself. This will come later though (my goal for v1 was a simple UCI-stable implementation). 

You can run this using `cargo run`, or you could go into the releases section and download binaries targetting your OS :) 