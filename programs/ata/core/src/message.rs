use borsh::{BorshDeserialize, BorshSerialize};
use lee_core::account::AccountId;

/// Messages to an ATA actor. `Create` and `CreateNft` name their owner and can be sent to any
/// ATA actor; spending messages act on the receiver's own holdings, `owner@ata`, and need the
/// owner's authorization. Holdings are public PDAs, even for private owners.
///
/// The ATA forwards each message to the derived holding, authorized by the holding's seed;
/// settlement is the asset program's own. A credit to a public recipient runs in the same
/// transaction; a credit to a private one waits for its recipient unless promoted.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "idl", spel_attrs::message)]
pub enum Message {
    /// Initialize `owner`'s derived holding of `definition`. Declare the holding's and the
    /// definition's token actors. Repeated creation keeps an existing balance.
    Create {
        token_program_id: AccountId,
        owner: AccountId,
        definition: AccountId,
    },
    /// Move `amount` from the owner's derived holding to the holding `to`, which must hold
    /// the same token.
    Transfer {
        token_program_id: AccountId,
        definition: AccountId,
        to: AccountId,
        amount: u128,
    },
    /// Burn `amount` from the owner's derived holding. Declare the holding's and the
    /// definition's token actors.
    Burn {
        token_program_id: AccountId,
        definition: AccountId,
        amount: u128,
    },
    /// Initialize `owner`'s derived NFT holding of `definition`. Declare the holding's and the
    /// definition's NFT actors.
    CreateNft {
        nft_program_id: AccountId,
        owner: AccountId,
        definition: AccountId,
    },
    /// Move the owner's whole master or copy to the holding `to`. NFT printing is not
    /// exposed by the ATA.
    TransferNft {
        nft_program_id: AccountId,
        definition: AccountId,
        to: AccountId,
    },
    /// Burn master units or the owner's copy. Declare the holding's and the definition's NFT
    /// actors.
    BurnNft {
        nft_program_id: AccountId,
        definition: AccountId,
        amount: u128,
    },
}
