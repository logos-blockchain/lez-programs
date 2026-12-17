use lee_core::account::{AccountId, Actor};
use serde_json::{json, Value};
use stablecoin_core::{
    compute_engine_pda, Engine, ProtocolParameters, RedemptionPriceState, StabilityFeeAccumulator,
    StablecoinState,
};

use super::{
    parse_stablecoin_program_id, DecodeProtocolParametersRequest,
    DecodeRedemptionPriceStateRequest, DecodeStabilityFeeAccumulatorRequest, StablecoinApiError,
    StablecoinResult,
};
use crate::{account::account_id_hex, AccountRead};

pub(super) fn engine(program: AccountId, read: &AccountRead) -> Result<Engine, StablecoinApiError> {
    let bytes = read.state(Actor::new(compute_engine_pda(program), program))?;
    if bytes.is_empty() {
        return Err(StablecoinApiError::new("not_initialized"));
    }
    match borsh::from_slice(&bytes) {
        Ok(StablecoinState::Engine(engine)) => Ok(engine),
        _ => Err(StablecoinApiError::new("invalid_engine_data")),
    }
}

pub fn decode_protocol_parameters(request: DecodeProtocolParametersRequest) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    Ok(parameters_value(
        compute_engine_pda(program),
        &engine(program, &request.engine)?.parameters,
    ))
}

pub fn decode_stability_fee_accumulator(
    request: DecodeStabilityFeeAccumulatorRequest,
) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    Ok(stability_fee_accumulator_value(
        compute_engine_pda(program),
        &engine(program, &request.engine)?.fee,
    ))
}

pub fn decode_redemption_price_state(
    request: DecodeRedemptionPriceStateRequest,
) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    Ok(redemption_price_state_value(
        compute_engine_pda(program),
        &engine(program, &request.engine)?.redemption,
    ))
}
fn parameters_value(
    account_id: lee_core::account::AccountId,
    parameters: &ProtocolParameters,
) -> Value {
    json!({
        "accountId": account_id.to_string(),
        "accountIdHex": account_id_hex(account_id),
        "minimumDebtAmount": parameters.minimum_debt_amount.to_string(),
        "debtCeiling": parameters.debt_ceiling.to_string(),
        "tokenProgramId": parameters.token_program_id.to_string(),
        "tokenProgramIdHex": account_id_hex(parameters.token_program_id),
        "adminId": parameters.admin_account_id.to_string(),
        "adminIdHex": account_id_hex(parameters.admin_account_id),
        "freezeAuthorityId": parameters.freeze_authority_account_id.to_string(),
        "freezeAuthorityIdHex": account_id_hex(parameters.freeze_authority_account_id),
        "stablecoinDefinitionId": parameters.stablecoin_definition_id.to_string(),
        "stablecoinDefinitionIdHex": account_id_hex(parameters.stablecoin_definition_id),
        "collateralDefinitionId": parameters.collateral_definition_id.to_string(),
        "collateralDefinitionIdHex": account_id_hex(parameters.collateral_definition_id),
        "marketPriceOracleId": parameters.market_price_oracle_id.to_string(),
        "marketPriceOracleIdHex": account_id_hex(parameters.market_price_oracle_id),
        "marketPriceOracleProgramId": parameters.market_price_oracle_program_id.to_string(),
        "marketPriceOracleProgramIdHex": account_id_hex(parameters.market_price_oracle_program_id),
        "stabilityFeePerMillisecond": parameters.stability_fee_per_millisecond.to_string(),
        "controllerProportionalGain": parameters.controller_proportional_gain.to_string(),
        "controllerIntegralGain": parameters.controller_integral_gain.to_string(),
        "minimumCollateralizationRatio": parameters.minimum_collateralization_ratio.to_string(),
        "minimumMillisecondsBetweenRateUpdates":
            parameters.minimum_milliseconds_between_rate_updates.to_string(),
        "maximumOraclePriceAgeMilliseconds":
            parameters.maximum_oracle_price_age_milliseconds.to_string(),
        "isFrozen": parameters.is_frozen,
    })
}

fn stability_fee_accumulator_value(
    account_id: lee_core::account::AccountId,
    accumulator: &StabilityFeeAccumulator,
) -> Value {
    json!({
        "accountId": account_id.to_string(),
        "accountIdHex": account_id_hex(account_id),
        "totalNormalizedDebtAmount": accumulator.total_normalized_debt.to_string(),
        "accumulatedRateAtLastAccrual":
            accumulator.accumulated_rate_at_last_accrual.to_string(),
        "lastAccruedAt": accumulator.last_accrued_at.to_string(),
    })
}

fn redemption_price_state_value(
    account_id: lee_core::account::AccountId,
    state: &RedemptionPriceState,
) -> Value {
    json!({
        "accountId": account_id.to_string(),
        "accountIdHex": account_id_hex(account_id),
        "redemptionPriceAtLastUpdate": state.redemption_price_at_last_update.to_string(),
        "redemptionRatePerMillisecond": state.redemption_rate_per_millisecond.to_string(),
        "controllerIntegralTerm": state.controller_integral_term.to_string(),
        "lastUpdatedAt": state.last_updated_at.to_string(),
    })
}
