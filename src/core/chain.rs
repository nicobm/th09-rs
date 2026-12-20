//! Priority-ordered calc/draw callback chain (`Chain.hpp`, `Chain.cpp`).
//!
//! The C++ version uses intrusive doubly-linked lists of function pointers.
//! This safe Rust model keeps the same insertion order and return-code
//! semantics. Callbacks borrow their payload mutably; the chain itself is not
//! re-entered while a callback runs.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ChainResult {
    ContinueAndRemoveJob = 0,
    Continue = 1,
    ExecuteAgain = 2,
    Break = 3,
    ExitGameSuccess = 4,
    ExitGameError = 5,
    RestartFromFirstJob = 6,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    /// Original return value for a normal walk (`Break` returns `Completed(1)`).
    Completed(i32),
    ExitSuccess,
    ExitError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(u64);

#[derive(Clone, Debug)]
struct Node<T> {
    id: NodeId,
    priority: i16,
    tag: u8,
    payload: T,
}

#[derive(Clone, Debug)]
pub struct PriorityChain<T> {
    calc: Vec<Option<Node<T>>>,
    draw: Vec<Option<Node<T>>>,
    next_id: u64,
}

impl<T> Default for PriorityChain<T> {
    fn default() -> Self {
        Self {
            calc: Vec::new(),
            draw: Vec::new(),
            next_id: 0,
        }
    }
}

impl<T> PriorityChain<T> {
    pub fn new() -> Self {
        Self::default()
    }

    fn list_mut(&mut self, calc: bool) -> &mut Vec<Option<Node<T>>> {
        if calc { &mut self.calc } else { &mut self.draw }
    }

    fn list(&self, calc: bool) -> &[Option<Node<T>>] {
        if calc { &self.calc } else { &self.draw }
    }

    fn add(&mut self, calc: bool, priority: i16, tag: u8, payload: T) -> NodeId {
        let id = NodeId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        let list = self.list_mut(calc);
        let index = list
            .iter()
            .position(|n| n.as_ref().is_some_and(|n| n.priority > priority))
            .unwrap_or(list.len());
        list.insert(
            index,
            Some(Node {
                id,
                priority,
                tag,
                payload,
            }),
        );
        id
    }

    pub fn add_calc(&mut self, priority: i16, tag: u8, payload: T) -> NodeId {
        self.add(true, priority, tag, payload)
    }

    pub fn add_draw(&mut self, priority: i16, tag: u8, payload: T) -> NodeId {
        self.add(false, priority, tag, payload)
    }

    pub fn remove(&mut self, id: NodeId) -> bool {
        for list in [&mut self.calc, &mut self.draw] {
            if let Some(pos) = list
                .iter()
                .position(|n| n.as_ref().is_some_and(|n| n.id == id))
            {
                list.remove(pos);
                return true;
            }
        }
        false
    }

    pub fn clear(&mut self) {
        self.calc.clear();
        self.draw.clear();
    }

    pub fn clear_calc(&mut self) {
        self.calc.clear();
    }

    pub fn clear_draw(&mut self) {
        self.draw.clear();
    }

    pub fn len_calc(&self) -> usize {
        self.calc.iter().filter(|n| n.is_some()).count()
    }

    pub fn len_draw(&self) -> usize {
        self.draw.iter().filter(|n| n.is_some()).count()
    }

    pub fn priorities_calc(&self) -> Vec<i16> {
        self.list(true)
            .iter()
            .filter_map(|n| n.as_ref().map(|n| n.priority))
            .collect()
    }

    pub fn priorities_draw(&self) -> Vec<i16> {
        self.list(false)
            .iter()
            .filter_map(|n| n.as_ref().map(|n| n.priority))
            .collect()
    }

    /// Run one chain (`RunCalcChain` / `RunDrawChain`).
    pub fn run(
        &mut self,
        calc: bool,
        mut callback: impl FnMut(&mut T, u8) -> ChainResult,
    ) -> RunOutcome {
        'restart: loop {
            let mut updated = 0i32;
            let mut i = 0usize;
            while i < self.list(calc).len() {
                let Some(mut node) = self.list_mut(calc)[i].take() else {
                    i += 1;
                    continue;
                };
                let result = loop {
                    let r = callback(&mut node.payload, node.tag);
                    if r != ChainResult::ExecuteAgain {
                        break r;
                    }
                };
                match result {
                    ChainResult::ContinueAndRemoveJob => {
                        // Slot i is currently None and is removed, so the next
                        // node shifts into position i.
                        self.list_mut(calc).remove(i);
                        updated = updated.wrapping_add(1);
                    }
                    ChainResult::Continue => {
                        self.list_mut(calc)[i] = Some(node);
                        updated = updated.wrapping_add(1);
                        i += 1;
                    }
                    ChainResult::Break => {
                        self.list_mut(calc)[i] = Some(node);
                        return RunOutcome::Completed(1);
                    }
                    ChainResult::ExitGameSuccess => {
                        self.list_mut(calc)[i] = Some(node);
                        return RunOutcome::ExitSuccess;
                    }
                    ChainResult::ExitGameError => {
                        self.list_mut(calc)[i] = Some(node);
                        return RunOutcome::ExitError;
                    }
                    ChainResult::RestartFromFirstJob => {
                        self.list_mut(calc)[i] = Some(node);
                        continue 'restart;
                    }
                    ChainResult::ExecuteAgain => {
                        self.list_mut(calc)[i] = Some(node);
                        continue;
                    }
                }
            }
            return RunOutcome::Completed(updated);
        }
    }

    pub fn run_calc(&mut self, callback: impl FnMut(&mut T, u8) -> ChainResult) -> RunOutcome {
        self.run(true, callback)
    }

    pub fn run_draw(&mut self, callback: impl FnMut(&mut T, u8) -> ChainResult) -> RunOutcome {
        self.run(false, callback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Ev {
        N(u8, i32),
    }

    #[test]
    fn ordering_and_results() {
        let mut chain: PriorityChain<Ev> = PriorityChain::new();
        chain.add_calc(10, 1, Ev::N(1, 0));
        chain.add_calc(5, 2, Ev::N(2, 0));
        chain.add_calc(10, 3, Ev::N(3, 0));
        chain.add_draw(7, 4, Ev::N(4, 0));
        assert_eq!(chain.priorities_calc(), [5, 10, 10]);
        assert_eq!(chain.priorities_draw(), [7]);
        assert_eq!(chain.len_calc(), 3);

        let mut seen = Vec::new();
        let outcome = chain.run_calc(|ev, tag| {
            let Ev::N(k, count) = ev;
            seen.push((*k, tag));
            *count += 1;
            if *k == 2 {
                ChainResult::ContinueAndRemoveJob
            } else {
                ChainResult::Continue
            }
        });
        assert_eq!(outcome, RunOutcome::Completed(3));
        assert_eq!(seen, [(2, 2), (1, 1), (3, 3)]);
        assert_eq!(chain.len_calc(), 2);
        assert_eq!(
            chain.run_draw(|_, _| ChainResult::Break),
            RunOutcome::Completed(1)
        );
    }
}
