/*
    search.rs
    author: xeno (Xavier T.)

    This file handles the management and logic of searching
*/

use std::{sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{Receiver, Sender, TryRecvError}}, time::{Duration, Instant}};

use crate::{attacks::attackers, board::{self, BLACK, Board, KING, Move, PAWN, WHITE, apply_move, board_has, color_board, move_uci, uci_move}, evaluation::evaluate, moves::legal_moves};

#[derive(Default)]
pub(crate) struct SearchLimits {
    pub(crate) wtime: Option<i64>, //
    pub(crate) btime: Option<i64>, //
    pub(crate) winc: Option<u32>, //x
    pub(crate) binc: Option<u32>, //x
    pub(crate) movestogo: Option<u32>, //x
    pub(crate) movetime: Option<u32>,
    pub(crate) depth: Option<u32>, //
    pub(crate) maxnodes: Option<u64>, //
    pub(crate) infinite: bool, //?
    pub(crate) pondering: bool
}

pub(crate) enum SearchCommand {
    Go(Board, SearchLimits), //need to figure out what parameters I need
    Ponderhit(),
    Stop()
}

pub(crate) fn passive(rx: Receiver<SearchCommand>, tx: Sender<String>, stopflag: Arc<AtomicBool>, ponderflag: Arc<AtomicBool>) {
    loop {
        match rx.recv(){
        Ok(msg) => {
            match msg {
                //recieved board from main with limits
                SearchCommand::Go(b, lim) => {
                    let inf = lim.infinite; //taken out early to not worry about borrowing
                    let bestmove = search(b, lim, &stopflag, &ponderflag, &tx);
                    // send bestmove back?
                    while (inf || ponderflag.load(Ordering::Relaxed)) && !stopflag.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(1)); //wait if uci shouldn't get best move
                    }

                    match bestmove {
                        Some((mv, None)) => {let _ = tx.send(format!("bestmove {}", move_uci(mv)));},
                        Some((mv, Some(pmv))) => {let _ = tx.send(format!("bestmove {} ponder {}", move_uci(mv), move_uci(pmv)));}
                        None => {let _ = tx.send(String::from("bestmove 0000"));}
                    };
                },
                SearchCommand::Ponderhit() =>{},
                SearchCommand::Stop() => {},
            }
        }
        Err(_) => {}
        }
    }
}

// for now just chooses a random move when it can
pub(crate) fn search(board: Board, limits: SearchLimits, stopflag: &AtomicBool, ponderflag: &AtomicBool, tx: &Sender<String>) -> Option<(Move, Option<Move>)> {
    

    let mut timestamp = Instant::now();
    let mut pondering = limits.pondering;

    let moves = legal_moves(&board);

    let mut budget = {
        if limits.movetime.is_some() {Duration::from_millis(limits.movetime.unwrap() as u64)}
        else {Duration::from_hours(24)} //arbitrary super high value
    };

    budget = {if board.next == WHITE && limits.wtime.is_some() {
        let frac = limits.wtime.unwrap() / limits.movestogo.unwrap_or(25).max(1) as i64 ;
        Duration::from_millis(frac.max(0) as u64).min(budget)
    }else{
        if board.next == BLACK && limits.btime.is_some() {
        let frac = limits.btime.unwrap() / limits.movestogo.unwrap_or(25).max(1) as i64 ;
        Duration::from_millis(frac.max(0) as u64).min(budget)
    }else{
        budget
    }
    }
    };

    budget = budget.max(Duration::from_millis(10)) - Duration::from_millis(10);

    let softbudget = budget*4/5;


    if moves.is_empty(){
        return None;
    }

    let mut out = (moves[0], None);

    let mut nodes: u64 = 0;

    //iterative deepening to target depth (if no target depth, arbitrary unreachable value)
    for d in 1..=limits.depth.unwrap_or(99999) {
        let mut iterbest: Vec<(Move, Option<Move>)> = Vec::new();
        if stopflag.load(Ordering::Relaxed) {break;}
        if pondering && !ponderflag.load(Ordering::Relaxed){pondering = false; timestamp = Instant::now();}
        if !pondering && !limits.infinite && timestamp.elapsed() >= softbudget {break;} 
        let mut bestscore = if board.next == WHITE {-1000000} else {1000000};
        for &m in &moves {
            let mut clone = board.clone();
            let _ = apply_move(&mut clone, m);

            match recsearch(clone, i64::from(d-1), i32::MIN, i32::MAX, stopflag, ponderflag, &mut pondering, &mut nodes, &limits, &mut timestamp, budget) {
                Some((s, ps)) => {
                    if s == bestscore {
                        iterbest.push((m, ps));
                    }
                    if board.next == WHITE && s > bestscore {bestscore = s; iterbest.clear(); iterbest.push((m, ps));}
                    if board.next == BLACK && s < bestscore {bestscore = s; iterbest.clear(); iterbest.push((m, ps));}  
                },
                None => {return Some(out);}
            };            
        }
        if !stopflag.load(Ordering::Relaxed) {
            out = iterbest[fastrand::usize(..iterbest.len())];
        }

        let timing = timestamp.elapsed().as_millis();
        let nps = 1000000000 * u128::from(nodes) / timestamp.elapsed().as_nanos().max(1);

        let mut info = format!("info depth {d} time {timing} nodes {nodes} nps {nps}");
        if bestscore.abs() != 100000 {
            if board.next==WHITE{
                info.push_str(&format!(" score cp {bestscore}"));
            }else{
                bestscore *= -1;
                info.push_str(&format!(" score cp {bestscore}"));
            }
        }
        let _ = tx.send(info);
    }


    Some(out)
}


// simple minimax implementation
fn recsearch(board: Board, depth: i64, mut alpha: i32, mut beta: i32, stopflag: &AtomicBool, ponderflag: &AtomicBool, pondering: &mut bool, nodes: &mut u64, limits: &SearchLimits, timestamp: &mut Instant, budget: Duration) -> Option<(i32, Option<Move>)> {

    
    if *nodes & 1023 == 0 { //every 1024 nodes
        if stopflag.load(Ordering::Relaxed) {return None;}
        if *pondering && !ponderflag.load(Ordering::Relaxed){
            *pondering = false; *timestamp = Instant::now();
        }
    }
    if limits.maxnodes.is_some_and(|n| *nodes >= n) {
        return None;
    }
    if !*pondering && !limits.infinite && timestamp.elapsed() >= budget {return None;}
    
    *nodes += 1;

    let mut moves = legal_moves(&board);

    const MAX_Q: i64 = 8; //how far quiescence can search

    if moves.is_empty() || depth <= -MAX_Q {
        return Some((evaluate(&board, &moves), None));
    }

    let mut out = if board.next == WHITE {-1000000} else {1000000};
    let mut best_mv = None;

    if depth <= 0 { //where quiescence does its search
        //see https://chessprogramming.org/Quiescence_Search for more information

        let q_enemy = color_board(&board, 1-board.next);
        let q_all = q_enemy | color_board(&board, board.next);

        if 0 == attackers(&board, 1-board.next, q_all, 
            board.boards[board.next][KING].trailing_zeros()){
            
            out = evaluate(&board, &moves); //stand pat score

            if board.next == WHITE {alpha = alpha.max(out);}
            else {beta = beta.min(out);}

            if alpha >= beta {
                return Some((out, None));
            }

            moves.retain(|m| {
                m.promotion.is_some() ||
                board_has(q_enemy, m.to) ||
                (board.enp == Some(m.to) && board_has(board.boards[board.next][PAWN], m.from))
            });

        }
    }

    for m in moves {
        let mut clone = board.clone();
        let _ = apply_move(&mut clone, m);

        let (eval, _) = recsearch(clone, depth - 1, alpha, beta, stopflag, ponderflag, pondering, nodes, limits, timestamp, budget)?;

        if board.next == WHITE {
            if eval > out {out = eval; best_mv = Some(m);}
            alpha = alpha.max(out);
        }
        else {
            if eval < out {out = eval; best_mv = Some(m);}
            beta = beta.min(out);}

        if alpha >= beta {break;}
    }
    Some((out, best_mv))
}

/* 
pub(crate) fn passive(hold: bool, rx: std::sync::mpsc::Receiver<SearchCommand>) -> Option<()> { //need to add status
    // passive is the main worker/coordinator, waits for recv when idle
    // when hold is true (no searching), waits for input before calling active. returns nothing, or move when stopped
    // when hold is false (called from active), quickly checks for state update. returns status updat

    // hold = true, waits

    if hold {
        match rx.recv(){
        Ok(msg) => {
            match msg {
                //recieved board from main with limits
                SearchCommand::Go(b, lim) => {},
                SearchCommand::Ponderhit() =>{},
                SearchCommand::Stop() => {},
            }
        }
        Err(_) => {}
        }
    }else{
        match rx.try_recv(){
            Ok(msg) => {
                match msg {
                    //recieved board from main with limits
                    SearchCommand::Go(b, lim) => {},
                    SearchCommand::Ponderhit() =>{},
                    SearchCommand::Stop() => {},
                }
            },
            Err(TryRecvError::Empty) => {return Some(());},
            Err(TryRecvError::Disconnected) => {},
        }
    }
    
    
}

fn active(board: Board, maxdepth: usize){ //implementation of minimax
    //every n operations call the passive thread for updates
    let moves = legal_moves(&board);


}*/