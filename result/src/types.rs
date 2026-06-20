//! Core result types for SVM program execution.

use {
    solana_account::Account, solana_instruction::error::InstructionError,
    solana_program_error::ProgramError, solana_pubkey::Pubkey,
    solana_transaction_error::TransactionError,
};
#[cfg(feature = "inner-instructions")]
use {solana_message::SanitizedMessage, solana_transaction_status_client_types::InnerInstruction};

/// The result code of the program's execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProgramResult {
    /// The program executed successfully.
    Success,
    /// The program returned an error.
    Failure(ProgramError),
    /// Mollusk encountered an error while executing the program.
    UnknownError(InstructionError),
}

impl ProgramResult {
    /// Returns `true` if the program succeeded.
    pub const fn is_ok(&self) -> bool {
        matches!(self, ProgramResult::Success)
    }

    /// Returns `true` if the program returned an error.
    pub const fn is_err(&self) -> bool {
        !self.is_ok()
    }
}

impl From<Result<(), InstructionError>> for ProgramResult {
    fn from(result: Result<(), InstructionError>) -> Self {
        match result {
            Ok(()) => ProgramResult::Success,
            Err(err) => {
                if let Ok(program_error) = ProgramError::try_from(err.clone()) {
                    ProgramResult::Failure(program_error)
                } else {
                    ProgramResult::UnknownError(err)
                }
            }
        }
    }
}

/// A single account as it appeared in one executed instruction frame.
///
/// Carries the per-frame privileges (`is_signer`/`is_writable`) that the
/// RPC-shaped `inner_instructions`/`CompiledInstruction` representation
/// discards: there, an inner account is just an index, so the
/// caller-conferred signer bit (notably the `invoke_signed` PDA signer) is
/// lost at the API boundary even though the executor held it.
#[cfg(feature = "inner-instructions")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecutedAccount {
    /// The account's pubkey, resolved from its transaction-wide index.
    pub pubkey: Pubkey,
    /// Whether this account signed for this frame (CPI signers included).
    pub is_signer: bool,
    /// Whether this account was writable in this frame.
    pub is_writable: bool,
}

/// One frame of the execution trace: a top-level instruction or a CPI.
///
/// Unlike [`InstructionResult::inner_instructions`], the execution trace
/// retains the top-level frame (`stack_height == 1`) and resolves every
/// account to its pubkey with privileges, so a consumer can reconstruct the
/// full authority/ownership graph rather than just the CPI call shape.
#[cfg(feature = "inner-instructions")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecutedInstruction {
    /// 1 for a top-level instruction; increases by one per CPI nesting level.
    pub stack_height: u32,
    /// The invoked program's id, resolved from its transaction-wide index.
    pub program_id: Pubkey,
    /// The instruction's accounts, in order, with per-frame privileges.
    pub accounts: Vec<ExecutedAccount>,
    /// The raw instruction data passed to the program.
    pub data: Vec<u8>,
}

/// The overall result of the instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstructionResult {
    /// The number of compute units consumed by the instruction.
    pub compute_units_consumed: u64,
    /// The time taken to execute the instruction.
    pub execution_time: u64,
    /// The result code of the program's execution.
    pub program_result: ProgramResult,
    /// The raw result of the program's execution.
    pub raw_result: Result<(), InstructionError>,
    /// The return data produced by the instruction, if any.
    pub return_data: Vec<u8>,
    /// The resulting accounts after executing the instruction.
    ///
    /// This includes all accounts provided to the processor, in the order
    /// they were provided. Any accounts that were modified will maintain
    /// their original position in this list, but with updated state.
    pub resulting_accounts: Vec<(Pubkey, Account)>,
    /// Inner instructions (CPIs) invoked during the instruction execution.
    ///
    /// Each entry represents a cross-program invocation made by the program,
    /// including the invoked instruction and the stack height at which it
    /// was called.
    #[cfg(feature = "inner-instructions")]
    pub inner_instructions: Vec<InnerInstruction>,
    /// The full execution trace: every frame (top-level and CPI) with its
    /// resolved program id and per-frame account privileges.
    ///
    /// This is the privilege-preserving companion to `inner_instructions`:
    /// where that drops account privileges into bare indices, this retains
    /// them, so the authority/ownership graph (including `invoke_signed`
    /// signers) can be reconstructed from a Mollusk run.
    #[cfg(feature = "inner-instructions")]
    pub execution_trace: Vec<ExecutedInstruction>,
    /// The compiled message used to execute the instruction.
    ///
    /// This can be used to map account indices in inner instructions back to
    /// their corresponding pubkeys via `message.account_keys()`.
    ///
    /// This is `None` when the result is loaded from a fuzz fixture, since
    /// fixtures don't contain the compiled message.
    #[cfg(feature = "inner-instructions")]
    pub message: Option<SanitizedMessage>,
}

impl Default for InstructionResult {
    fn default() -> Self {
        Self {
            compute_units_consumed: 0,
            execution_time: 0,
            program_result: ProgramResult::Success,
            raw_result: Ok(()),
            return_data: vec![],
            resulting_accounts: vec![],
            #[cfg(feature = "inner-instructions")]
            inner_instructions: vec![],
            #[cfg(feature = "inner-instructions")]
            execution_trace: vec![],
            #[cfg(feature = "inner-instructions")]
            message: None,
        }
    }
}

impl InstructionResult {
    /// Get an account from the resulting accounts by its pubkey.
    pub fn get_account(&self, pubkey: &Pubkey) -> Option<&Account> {
        self.resulting_accounts
            .iter()
            .find(|(k, _)| k == pubkey)
            .map(|(_, a)| a)
    }

    pub fn absorb(&mut self, other: Self) {
        self.compute_units_consumed += other.compute_units_consumed;
        self.execution_time += other.execution_time;
        self.program_result = other.program_result;
        self.raw_result = other.raw_result;
        self.return_data = other.return_data;
        self.resulting_accounts = other.resulting_accounts;
        #[cfg(feature = "inner-instructions")]
        {
            // Each chain element runs in its own transaction context, so these
            // reflect the most recent element (matching `inner_instructions`).
            self.inner_instructions = other.inner_instructions;
            self.execution_trace = other.execution_trace;
            self.message = other.message;
        }
    }
}

/// The result code of the last program's execution and its index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransactionProgramResult {
    /// The program executed successfully.
    Success,
    /// The program at this index returned an error.
    Failure(usize, ProgramError),
    /// Mollusk encountered an error while executing the program.
    UnknownError(usize, InstructionError),
}

impl TransactionProgramResult {
    /// Returns `true` if the transaction succeeded.
    pub const fn is_ok(&self) -> bool {
        matches!(self, TransactionProgramResult::Success)
    }

    /// Returns `true` if the transaction returned an error.
    pub const fn is_err(&self) -> bool {
        !self.is_ok()
    }
}

/// The overall result of the transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransactionResult {
    /// The number of compute units consumed by the transaction.
    pub compute_units_consumed: u64,
    /// The time taken to execute the transaction.
    pub execution_time: u64,
    /// The result code of the last program's execution and its index.
    pub program_result: TransactionProgramResult,
    /// The raw result of the program's execution.
    pub raw_result: Result<(), TransactionError>,
    /// The return data produced by the transaction, if any.
    pub return_data: Vec<u8>,
    /// The resulting accounts after executing the transaction.
    ///
    /// This includes all accounts provided to the processor, in the order
    /// they were provided. Any accounts that were modified will maintain
    /// their original position in this list, but with updated state.
    pub resulting_accounts: Vec<(Pubkey, Account)>,
    /// Inner instructions (CPIs) invoked during the transaction execution.
    ///
    /// Each entry represents a cross-program invocation made by the program,
    /// including the invoked instruction and the stack height at which it
    /// was called.
    #[cfg(feature = "inner-instructions")]
    pub inner_instructions: Vec<Vec<InnerInstruction>>,
    /// The full execution trace: every frame (top-level and CPI) across all
    /// instructions, with resolved program ids and per-frame account
    /// privileges. The privilege-preserving companion to `inner_instructions`.
    #[cfg(feature = "inner-instructions")]
    pub execution_trace: Vec<ExecutedInstruction>,
    /// The compiled message used to execute the transaction.
    ///
    /// This can be used to map account indices in inner instructions back to
    /// their corresponding pubkeys via `message.account_keys()`.
    ///
    /// This is `None` when the result is loaded from a fuzz fixture, since
    /// fixtures don't contain the compiled message.
    #[cfg(feature = "inner-instructions")]
    pub message: Option<SanitizedMessage>,
}

impl TransactionResult {
    /// Get an account from the resulting accounts by its pubkey.
    pub fn get_account(&self, pubkey: &Pubkey) -> Option<&Account> {
        self.resulting_accounts
            .iter()
            .find(|(k, _)| k == pubkey)
            .map(|(_, a)| a)
    }
}
