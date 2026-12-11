#![deny(unsafe_op_in_unsafe_fn)]

mod account;
mod ffi;
mod public_account;

pub mod api;

pub use account::{AccountRead, WalletAccount, WalletActorState};
pub use api::{
    accrue_stability_fee_plan, close_position_plan, current_global_state, decode_position,
    decode_protocol_parameters, decode_redemption_price_state, decode_stability_fee_accumulator,
    deposit_collateral_plan, freeze_plan, generate_debt_plan, initialize_program_plan,
    open_position_plan, position_addresses, position_health, position_info, program_info,
    redemption_rate_update_quote, refresh_globals_plan, repay_debt_plan, set_admin_plan,
    set_controller_gains_plan, set_debt_limits_plan, set_freeze_authority_plan,
    set_market_price_oracle_plan, set_minimum_collateralization_ratio_plan,
    set_stability_fee_per_millisecond_plan, set_timing_parameters_plan, unfreeze_plan,
    update_redemption_rate_plan, withdraw_collateral_plan, AccrueStabilityFeePlanRequest,
    AdminPlanContext, ClosePositionPlanRequest, CurrentGlobalStateRequest, DecodePositionRequest,
    DecodeProtocolParametersRequest, DecodeRedemptionPriceStateRequest,
    DecodeStabilityFeeAccumulatorRequest, DepositCollateralPlanRequest, FreezeAuthorityPlanRequest,
    GenerateDebtPlanRequest, InitializeProgramPlanRequest, OpenPositionPlanRequest,
    PositionAddressesRequest, PositionHealthRequest, PositionInfoRequest, ProgramInfoRequest,
    RedemptionRateUpdateQuoteRequest, RefreshGlobalsPlanRequest, RepayDebtPlanRequest,
    SetAdminPlanRequest, SetControllerGainsPlanRequest, SetDebtLimitsPlanRequest,
    SetFreezeAuthorityPlanRequest, SetMarketPriceOraclePlanRequest,
    SetMinimumCollateralizationRatioPlanRequest, SetStabilityFeePerMillisecondPlanRequest,
    SetTimingParametersPlanRequest, StablecoinApiError, StablecoinResponse, StablecoinResult,
    UpdateRedemptionRatePlanRequest, WithdrawCollateralPlanRequest,
};
