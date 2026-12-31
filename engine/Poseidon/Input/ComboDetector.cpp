#include <Poseidon/Input/ComboDetector.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/Input.h>
#endif

namespace Poseidon
{

#if POSEIDON_USE_RUST

void ComboDetector::Send(int event, float deltaMs)
{
    prs_combo combo = {doubleTapWindowMs,  holdThresholdMs, timer_, holdTimer_, static_cast<int32_t>(state_),
                       doubleTapDetected_, holdDetected_};
    prs_combo_event(&combo, event, deltaMs);
    timer_ = combo.timer;
    holdTimer_ = combo.hold_timer;
    state_ = static_cast<ComboState>(combo.state);
    doubleTapDetected_ = combo.double_tap;
    holdDetected_ = combo.hold;
}

void ComboDetector::Update(float deltaMs)
{
    Send(PRS_COMBO_FRAME, deltaMs);
}

void ComboDetector::OnPress()
{
    Send(PRS_COMBO_PRESS);
}

void ComboDetector::OnRelease()
{
    Send(PRS_COMBO_RELEASE);
}

void ComboDetector::Reset()
{
    Send(PRS_COMBO_RESET);
}

#else

void ComboDetector::Update(float deltaMs)
{
    doubleTapDetected_ = false;

    switch (state_)
    {
        case ComboState::WaitSecondTap:
            timer_ += deltaMs;
            if (timer_ > doubleTapWindowMs)
            {
                state_ = ComboState::Idle;
                timer_ = 0.0f;
            }
            break;

        case ComboState::Holding:
            holdTimer_ += deltaMs;
            if (holdTimer_ >= holdThresholdMs && !holdDetected_)
                holdDetected_ = true;
            break;

        default:
            break;
    }
}

void ComboDetector::OnPress()
{
    pressed_ = true;

    if (state_ == ComboState::WaitSecondTap)
    {
        doubleTapDetected_ = true;
        state_ = ComboState::Holding;
        holdTimer_ = 0.0f;
        holdDetected_ = false;
    }
    else
    {
        state_ = ComboState::Holding;
        holdTimer_ = 0.0f;
        holdDetected_ = false;
    }
}

void ComboDetector::OnRelease()
{
    pressed_ = false;

    if (state_ == ComboState::Holding)
    {
        if (holdTimer_ < doubleTapWindowMs)
        {
            state_ = ComboState::WaitSecondTap;
            timer_ = 0.0f;
        }
        else
        {
            state_ = ComboState::Idle;
        }
        holdDetected_ = false;
    }
}

void ComboDetector::Reset()
{
    state_ = ComboState::Idle;
    timer_ = 0.0f;
    holdTimer_ = 0.0f;
    pressed_ = false;
    doubleTapDetected_ = false;
    holdDetected_ = false;
}

#endif
} // namespace Poseidon
