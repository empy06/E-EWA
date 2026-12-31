#include <Poseidon/Input/MouseState.hpp>
#include <cmath>
#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Time/Time.hpp>
#if POSEIDON_USE_RUST
#include <Poseidon/Input/RustInput.hpp>
#endif

namespace Poseidon
{

using Poseidon::Foundation::UITime;

void MouseState::BufferButton(int btn, bool down)
{
    if (btnCount_ >= kButtonBufferSize)
        return;
    btnBuffer_[btnCount_++] = {btn, down};
}

void MouseState::BufferMotion(float dx, float dy)
{
    bufDeltaX_ += dx;
    bufDeltaY_ += dy;
}

void MouseState::BufferWheel(float dy)
{
    bufWheel_ += dy * kWheelUnitsPerNotch;
}

void MouseState::DiscardBuffered()
{
    btnCount_ = 0;
    bufDeltaX_ = bufDeltaY_ = bufWheel_ = 0;
    smoothX_ = smoothY_ = 0;
}

#if POSEIDON_USE_RUST

static_assert(N_MOUSE_BUTTONS == PRS_MOUSE_BUTTONS);

bool MouseState::Update(CursorAccum& cursor, int gameFocusLost, bool lookAroundEnabled, UITime currentTime,
                        const CursorClamp* clamp, float cursorAspectRatio, float aimAspectRatio)
{
    const prs_mouse_buttons lent = {buttons, buttonsToDo, buttonsDoubleToDo, buttonsDoubleActive, buttonLastPressedMs_};
    prs_motion motion = {bufDeltaX_,
                         bufDeltaY_,
                         bufWheel_,
                         smoothX_,
                         smoothY_,
                         rawDeltaX,
                         rawDeltaY,
                         deltaX,
                         deltaY,
                         deltaZ,
                         cursorLastActive.toInt(),
                         turnLastActive.toInt()};
    const prs_mouse_settings settings = {sensitivityX,        sensitivityY,         reverseY,
                                         buttonsReversed,     tuning.baseScale,     tuning.dpiNormalize,
                                         tuning.mouseDpi,     tuning.referenceDpi,  tuning.smoothing,
                                         tuning.acceleration, tuning.accelExponent, tuning.menuCursorScale,
                                         tuning.extendedRange};
    const prs_mouse_frame frame = {currentTime.toInt(), gameFocusLost,
                                   lookAroundEnabled,   Rust::Same<const prs_bounds>(clamp),
                                   cursorAspectRatio,   aimAspectRatio};
    const bool keyboardTurn = prs_mouse_update(&lent, &motion, Rust::Same<prs_button_event>(&btnBuffer_[0]), btnCount_,
                                               &settings, Rust::Cursor(cursor), &frame, &doubleClickToDo);
    btnCount_ = 0;

    bufDeltaX_ = motion.pending_x;
    bufDeltaY_ = motion.pending_y;
    bufWheel_ = motion.pending_wheel;
    smoothX_ = motion.smooth_x;
    smoothY_ = motion.smooth_y;
    rawDeltaX = motion.raw_x;
    rawDeltaY = motion.raw_y;
    deltaX = motion.delta_x;
    deltaY = motion.delta_y;
    deltaZ = motion.delta_wheel;
    cursorLastActive = UITime(motion.cursor_active);
    turnLastActive = UITime(motion.turn_active);

    left = buttons[0] > 0;
    right = buttons[1] > 0;
    middle = buttons[2] > 0;
    leftToDo = buttonsToDo[0];
    rightToDo = buttonsToDo[1];
    middleToDo = buttonsToDo[2];
    return keyboardTurn;
}

#else

bool MouseState::Update(CursorAccum& cursor, int gameFocusLost, bool lookAroundEnabled, UITime currentTime,
                        const CursorClamp* clamp, float cursorAspectRatio, float aimAspectRatio)
{
    // Reset per-frame edge state
    leftToDo = false;
    rightToDo = false;
    middleToDo = false;
    doubleClickToDo = false;

    for (int i = 0; i < N_MOUSE_BUTTONS; i++)
    {
        buttonsToDo[i] = false;
        buttonsDoubleToDo[i] = false;
    }

    deltaX = 0;
    deltaY = 0;
    deltaZ = 0;
    rawDeltaX = 0;
    rawDeltaY = 0;

    // Process buffered button events
    for (int i = 0; i < btnCount_; i++)
    {
        int btn = btnBuffer_[i].btn;
        if (buttonsReversed && btn < 2)
            btn = 1 - btn;

        if (btn >= 0 && btn < N_MOUSE_BUTTONS)
        {
            if (btnBuffer_[i].down)
            {
                buttons[btn] = true;
                buttonsToDo[btn] = true;
                const int nowMs = currentTime.toInt();
                if (buttonLastPressedMs_[btn] != 0 && nowMs - buttonLastPressedMs_[btn] <= kDoubleClickWindowMs)
                {
                    buttonsDoubleToDo[btn] = true;
                    buttonsDoubleActive[btn] = true;
                    doubleClickToDo = true;
                }
                buttonLastPressedMs_[btn] = nowMs;
            }
            else
            {
                buttons[btn] = false;
                buttonsDoubleActive[btn] = false;
            }
        }
    }
    btnCount_ = 0;

    rawDeltaX = bufDeltaX_;
    rawDeltaY = bufDeltaY_;

    // Tuning pipeline, each stage a no-op at default tuning: smoothing → DPI → accel → sens·baseScale.
    float inX = bufDeltaX_;
    float inY = bufDeltaY_;

    if (tuning.smoothing > 0.0f)
    {
        const float alpha = 1.0f - tuning.smoothing;
        smoothX_ += (inX - smoothX_) * alpha;
        smoothY_ += (inY - smoothY_) * alpha;
        inX = smoothX_;
        inY = smoothY_;
    }
    else
    {
        smoothX_ = inX; // keep state coherent if smoothing is enabled later
        smoothY_ = inY;
    }

    const float dpi = tuning.DpiFactor();

    if (tuning.acceleration && tuning.accelExponent > 1.0f)
    {
        const float speed = std::sqrt(inX * inX + inY * inY);
        const float mult = std::pow(1.0f + speed, tuning.accelExponent - 1.0f);
        inX *= mult;
        inY *= mult;
    }

    deltaX = inX * sensitivityX * tuning.baseScale * dpi;
    deltaY = inY * sensitivityY * tuning.baseScale * dpi;
    deltaZ = bufWheel_;
    bufDeltaX_ = bufDeltaY_ = bufWheel_ = 0;

    // Update convenience booleans
    left = buttons[0] > 0;
    right = buttons[1] > 0;
    middle = buttons[2] > 0;
    leftToDo = buttonsToDo[0];
    rightToDo = buttonsToDo[1];
    middleToDo = buttonsToDo[2];

    // Scale horizontal movement by aspect ratio so it feels consistent with
    // vertical. Aim and the cursor use different aspect ratios because they
    // measure width differently: aiming spans the full window, but the cursor's
    // coordinates are relative to the HUD region (even though it can move past
    // it), so it must use the HUD region's aspect ratio to stay uniform on both axes.
    float aimMoveX = deltaX * (kCursorScaleY / aimAspectRatio);
    float cursorMoveX = deltaX * (kCursorScaleY / cursorAspectRatio);
    float moveY = deltaY * kCursorScaleY;

    saturate(aimMoveX, -kCursorLimitX, +kCursorLimitX);
    saturate(cursorMoveX, -kCursorLimitX, +kCursorLimitX);
    saturate(moveY, -kCursorLimitY, +kCursorLimitY);

    if (gameFocusLost <= 0)
    {
        cursor.aimDeltaX += aimMoveX;
        if (reverseY)
            cursor.aimDeltaY -= moveY;
        else
            cursor.aimDeltaY += moveY;
    }
    // The menu cursor can be scaled independently of look (menuCursorScale 1.0
    // == classic: cursor and aim move together).
    cursor.cursorX += cursorMoveX * tuning.menuCursorScale;
    cursor.cursorY += moveY * tuning.menuCursorScale;

    cursor.aimDeltaZ += kWheelToCursorScale * deltaZ;

    if (clamp)
    {
        saturate(cursor.cursorX, clamp->minX, clamp->maxX);
        saturate(cursor.cursorY, clamp->minY, clamp->maxY);
    }

    // Activity detection
    bool turnActiveThisFrame = false;
    if ((left | right | middle) || deltaX != 0.0f || deltaY != 0.0f || deltaZ != 0.0f ||
        fabs(cursor.aimDeltaY) + fabs(cursor.aimDeltaX) > kActivityThreshold)
    {
        cursorLastActive = currentTime;
    }
    if (deltaX != 0.0f || deltaY != 0.0f || fabs(cursor.aimDeltaY) + fabs(cursor.aimDeltaX) > kActivityThreshold)
    {
        if (!lookAroundEnabled)
            turnLastActive = currentTime;
        else
            turnActiveThisFrame = true; // caller should mark keyboard turn active
    }

    return turnActiveThisFrame;
}

#endif

void MouseState::FlushAndReset()
{
    deltaX = 0;
    deltaY = 0;
    deltaZ = 0;
    rawDeltaX = 0;
    rawDeltaY = 0;
}
} // namespace Poseidon
