#pragma once

/* C interface of poseidon-input. Keep in step with engine/PoseidonRs/Ffi/src/input.rs.

   The state of the devices belongs to C++. Structs of pointers lend it to Rust for one call. Times are those of
   UITime, except where they are called ticks. Buttons and axes are numbered as in InputSubsystem.hpp. */

#include <PoseidonRs/PoseidonRs.h>

#ifdef __cplusplus
extern "C"
{
#endif

    /* Sizes of the arrays. */
    enum
    {
        PRS_KEYS = 512,
        PRS_MOUSE_BUTTONS = 8,
        PRS_PAD_BUTTONS = 12,
        PRS_PAD_POV = 8,
        PRS_PAD_AXES = 8
    };

    typedef struct prs_text
    {
        const uint8_t* data;
        size_t size;
    } prs_text;

    /* Keyboard */

    /* Of a KeyboardState; each PRS_KEYS long. */
    typedef struct prs_keys
    {
        uint32_t* pressed;
        uint32_t* last_pressed;
        float* held;
        bool* edges;
        bool* double_edges;
        bool* double_held;
    } prs_keys;

    typedef struct prs_key_event
    {
        int32_t key;
        bool down;
        uint32_t ticks;
    } prs_key_event;

    typedef struct prs_cheats
    {
        bool trigger;
        bool waiting;
        prs_text typed;
    } prs_cheats;

    /* names has a name for each event, for keys that are neither letters nor digits, or is null if cheats do not wait
       for keys. Reply: what has been typed of a cheat, and the text of one that was completed. Returns its CheatCode,
       or 0. */
    int32_t prs_keyboard_update(const prs_keys* keys, const prs_key_event* events, const prs_text* names, size_t count,
                                prs_cheats* cheats, uint32_t ticks, uint32_t delta, bool enabled, prs_write_fn write,
                                void* context);
    void prs_keyboard_forget(const prs_keys* keys);

    /* Mouse */

    /* Of a MouseState; each PRS_MOUSE_BUTTONS long. */
    typedef struct prs_mouse_buttons
    {
        float* held;
        bool* edges;
        bool* double_edges;
        bool* double_held;
        int32_t* last_pressed;
    } prs_mouse_buttons;

    typedef struct prs_button_event
    {
        int32_t button;
        bool down;
    } prs_button_event;

    typedef struct prs_motion
    {
        float pending_x, pending_y, pending_wheel; /* since the last frame */
        float smooth_x, smooth_y;
        float raw_x, raw_y;
        float delta_x, delta_y, delta_wheel;
        int32_t cursor_active, turn_active;
    } prs_motion;

    typedef struct prs_mouse_settings
    {
        float sensitivity_x, sensitivity_y;
        bool reverse_y;
        bool buttons_reversed;
        /* MouseTuning */
        float base_scale;
        bool dpi_normalize;
        int32_t mouse_dpi, reference_dpi;
        float smoothing;
        bool acceleration;
        float accel_exponent;
        float menu_cursor_scale;
        bool extended_range;
    } prs_mouse_settings;

    /* MouseState::CursorAccum */
    typedef struct prs_cursor
    {
        float x, y;
        float aim_x, aim_y, aim_wheel;
    } prs_cursor;

    /* MouseState::CursorClamp */
    typedef struct prs_bounds
    {
        float min_x, max_x, min_y, max_y;
    } prs_bounds;

    typedef struct prs_mouse_frame
    {
        int32_t now;
        int32_t focus_lost;
        bool look_around;
        const prs_bounds* bounds; /* or null */
        float cursor_aspect;
        float aim_aspect;
    } prs_mouse_frame;

    /* Returns whether this counts as turning by keyboard. */
    bool prs_mouse_update(const prs_mouse_buttons* buttons, prs_motion* motion, const prs_button_event* events,
                          size_t count, const prs_mouse_settings* settings, prs_cursor* cursor,
                          const prs_mouse_frame* frame, bool* double_click);
    /* Of the whole window, for a UI that covers this part of it. */
    prs_bounds prs_cursor_bounds(float left, float top, float right, float bottom);
    /* 4:3 if there is no height. */
    float prs_aspect(int32_t width, int32_t height);

    /* Gamepad and what it sends to the menus */

    /* Of a GamepadState; as long as their names say. */
    typedef struct prs_gamepad
    {
        bool* pov;
        bool* pov_before;
        bool* pov_edges;
        float* buttons;
        bool* button_edges;
        float* axes;
        int32_t* last;
        int32_t* last_active;
        int32_t* big_last;
        int32_t* big_last_active;
    } prs_gamepad;

    typedef struct prs_pad_settings
    {
        bool reverse_y;
        float stick_dead_zone;
        float trigger_dead_zone;
        float look_sensitivity;
    } prs_pad_settings;

    /* As SDL has it. buttons are A, B, X, Y, LB, RB, two that are not used, Back, Start, and the sticks. */
    typedef struct prs_pad_reading
    {
        int16_t left_x, left_y, right_x, right_y;
        int16_t left_trigger, right_trigger;
        bool buttons[PRS_PAD_BUTTONS];
        bool up, down, left, right;
    } prs_pad_reading;

    typedef struct prs_pad_frame
    {
        int32_t now;
        int32_t focus_lost;
        const prs_pad_reading* reading; /* or null without a gamepad */
        const float* synthetic;         /* x and y of a left stick that stands in, or null */
        prs_pad_settings settings;
        bool enabled;
        bool camera_effect;
        bool editor;
    } prs_pad_frame;

    typedef struct prs_pad_outcome
    {
        bool moved;
        bool looked;
        bool escape; /* also press the Escape key */
    } prs_pad_outcome;

    /* Both live until the end of the program. */
    typedef struct prs_controller prs_controller;
    typedef struct prs_ui_queue prs_ui_queue;

    prs_controller* prs_controller_new(void);
    prs_pad_outcome prs_controller_update(prs_controller* controller, const prs_gamepad* pad, prs_cursor* cursor,
                                          prs_ui_queue* queue, const prs_pad_frame* frame);
    void prs_gamepad_disconnect(const prs_gamepad* pad);
    void prs_controller_set_engine(prs_controller* controller, float magnitude);
    void prs_controller_play(prs_controller* controller, float begin, float end, float seconds, uint32_t ticks);
    void prs_controller_motors(const prs_controller* controller, uint32_t ticks, uint16_t* left, uint16_t* right);

    typedef struct prs_ui_key
    {
        uint32_t key; /* SDL_Keycode */
        bool down;
    } prs_ui_key;

    /* ControllerUiScene */
    typedef struct prs_scene
    {
        int32_t kind;
        int32_t section_kind;
        uint32_t section_capabilities;
        int32_t section_owner;
        uint32_t capabilities;
        bool menu_fallback;
        bool consumes_left_stick;
        bool consumes_right_stick;
        bool confirm_is_pointer;
    } prs_scene;

    enum
    {
        PRS_ROUTE_DROP,    /* the scene has no use for the action */
        PRS_ROUTE_POINTER, /* it is a mouse button */
        PRS_ROUTE_WORLD    /* the world is asked first */
    };

    /* Actions are numbers of ControllerUiAction. */
    prs_ui_queue* prs_ui_queue_new(void);
    /* Returns whether there was room for the key. */
    bool prs_ui_queue_push_key(prs_ui_queue* queue, uint32_t key, bool down);
    void prs_ui_queue_push_action(prs_ui_queue* queue, int32_t action, bool fallback);
    void prs_ui_queue_push_text(prs_ui_queue* queue, const uint8_t* text, size_t size);
    /* Whether the left mouse button has to be released, after a click. */
    bool prs_ui_queue_take_release(prs_ui_queue* queue);
    void prs_ui_queue_clear(prs_ui_queue* queue);
    /* These return false at the end, which then is where the queue starts again. */
    bool prs_ui_queue_next_key(prs_ui_queue* queue, prs_ui_key* key);
    bool prs_ui_queue_next_char(prs_ui_queue* queue, uint32_t* code);
    bool prs_ui_queue_next_action(prs_ui_queue* queue, int32_t* action, bool* fallback);
    int32_t prs_ui_route(const prs_scene* scene, int32_t action);
    /* Queues the keys that an action stands for. Returns 1 if instead the left mouse button goes down, 0 if it goes up,
       and otherwise -1. */
    int32_t prs_ui_queue_send(prs_ui_queue* queue, int32_t action, bool pointer);

    /* Bindings and actions. Actions are numbers of UserAction, categories of ControlsCategory, contexts of
       InputContext. */

    /* Must be UAN. */
    enum
    {
        PRS_ACTIONS = 66
    };

    /* Of the KeyboardState, MouseState and GamepadState. */
    typedef struct prs_devices
    {
        float* keys;
        bool* key_edges;
        bool* key_double_edges;
        bool* key_double_held;
        float* mouse;
        bool* mouse_edges;
        bool* mouse_double_edges;
        bool* mouse_double_held;
        float* buttons;
        bool* button_edges;
        float* axes;
        bool* pov;
        bool* pov_edges;
        int32_t focus_lost;
        bool typing_cheat;
    } prs_devices;

    /* InputBinding */
    typedef struct prs_binding
    {
        uint32_t code;
        uint32_t modifier;
        int32_t mode;
        float scale;
    } prs_binding;

    typedef struct prs_bindings
    {
        const prs_binding* data;
        size_t count;
    } prs_bindings;

    /* InputProfile */
    typedef struct prs_profile
    {
        prs_bindings actions[PRS_ACTIONS];
    } prs_profile;

    float prs_input_key(const prs_devices* devices, uint32_t code, bool check_focus);
    bool prs_input_key_edge(const prs_devices* devices, uint32_t code, bool reset, bool check_focus);
    float prs_input_action(const prs_devices* devices, prs_bindings bindings, int32_t action, bool check_focus);
    /* context_done and done have a flag for each action. */
    bool prs_input_action_edge(const prs_devices* devices, prs_bindings bindings, int32_t action, bool* context_done,
                               bool* done, bool reset, bool check_focus);

    enum
    {
        PRS_DRIVE_FORWARD,
        PRS_DRIVE_FAST_FORWARD,
        PRS_DRIVE_STICK_FORWARD,
        PRS_DRIVE_STICK_LEFT
    };

    float prs_input_drive(const prs_devices* devices, const prs_profile* profile, int32_t which);

    typedef struct prs_movement
    {
        float forward, fast_forward, slow_forward, back;
        float left, right, up, down;
        float turn_left, turn_right;
        bool fire, fire_edge;
        bool look_around, look_around_toggled, look_around_changed;
    } prs_movement;

    /* Once per frame, with nothing done yet. */
    void prs_input_movement(const prs_devices* devices, const prs_profile* profile, bool* context_done, bool* done,
                            prs_cursor* cursor, prs_movement* movement);
    /* last_active is PRS_PAD_AXES long. */
    bool prs_input_on_recent_axis(prs_bindings bindings, int32_t* last_active, int32_t now);

    typedef struct prs_activity
    {
        int32_t keyboard_move, keyboard_cursor, keyboard_turn, keyboard_thrust;
        int32_t mouse_cursor, mouse_turn;
        int32_t pad_move, pad_thrust;
        bool pad_enabled;
        bool look_around;
    } prs_activity;

    /* The answers of the functions of InputSubsystem with these names. */
    typedef struct prs_active
    {
        bool mouse_turn;
        bool mouse_cursor;
        bool joystick;
        bool joystick_thrust;
        bool keyboard_cursor_more_recent;
        bool mouse_cursor_recently;
    } prs_active;

    prs_active prs_activity_active(const prs_activity* activity, int32_t now);
    void prs_activity_forget(prs_activity* activity, const prs_gamepad* pad, int32_t now);

    /* Limits x and y. */
    void prs_gamepad_set_left_stick(const prs_gamepad* pad, float* x, float* y, int32_t now);
    bool prs_gamepad_take_big_step(const prs_gamepad* pad, int32_t axis, int32_t now);

    /* Returns the index, or -1. */
    int32_t prs_bindings_find(prs_bindings bindings, const prs_binding* binding, bool code_only);
    /* See FindBindingConflict. */
    int32_t prs_bindings_conflict(const prs_profile* profile, int32_t code, int32_t modifier, int32_t except_action,
                                  int32_t except_slot);

    typedef struct prs_action
    {
        const char* name;
        bool is_axis;
        const uint32_t* codes; /* the default ones, also of the gamepad */
        size_t count;
    } prs_action;

    prs_action prs_action_info(int32_t action);
    int32_t prs_action_default_modifier(int32_t action, int32_t code);
    /* Without those of the gamepad. Writes at most capacity of them, and returns how many there are. */
    size_t prs_action_defaults(int32_t action, prs_binding* bindings, size_t capacity);

    const int32_t* prs_category_actions(int32_t category, size_t* count);
    const uint8_t* prs_category_contexts(int32_t category, size_t* count);
    const char* prs_category_name(int32_t category);
    /* Whether the page for the keyboard, or the one for the gamepad, shows the action. */
    bool prs_action_shown(int32_t action, int32_t category, bool gamepad);

    /* ControllerUiLayout */

    enum
    {
        PRS_LAYOUT_MENU,
        PRS_LAYOUT_EDITOR,
        PRS_LAYOUT_GAME
    };

    typedef struct prs_ui_dispatch
    {
        int32_t kind; /* ControllerUiDispatchKind */
        uint32_t key;
    } prs_ui_dispatch;

    prs_ui_dispatch prs_ui_layout_map(int32_t layout, int32_t action);

    /* ControllerUiRepeater: up, down, left and right */
    typedef struct prs_ui_repeater
    {
        struct
        {
            bool held;
            bool repeating;
            int32_t next;
        } states[4];
    } prs_ui_repeater;

    bool prs_ui_repeater_emit(prs_ui_repeater* repeater, int32_t action, bool pressed, int32_t now);
    void prs_ui_repeater_reset(prs_ui_repeater* repeater, int32_t action);
    void prs_ui_repeater_reset_all(prs_ui_repeater* repeater);

    /* ControllerUiScene */

    typedef struct prs_section
    {
        int32_t kind;
        uint32_t capabilities;
        int32_t owner;
    } prs_section;

    prs_section prs_section_new(int32_t kind, int32_t owner);
    /* For the kinds Menu, Gameplay, PauseMenu, EditorMap and EditorDialog. Only those of the editor have an owner. */
    prs_scene prs_scene_new(int32_t kind, int32_t owner);
    bool prs_scene_accepts(const prs_scene* scene, int32_t action);
    /* Reply: the prompts. */
    void prs_scene_prompts(const prs_scene* scene, prs_write_fn write, void* context);
    const char* prs_scene_name(int32_t kind);
    const char* prs_section_name(int32_t kind);

    /* ViewerController, ApplyViewerControls and InfantryController */

    typedef struct prs_viewer_input
    {
        float mouse_x, mouse_y;
        float wheel;
        bool left, right, middle;
        bool scrub_back, scrub_forward;
        bool help_key, slash, shift;
        /* Whether the keys for these went down. */
        bool play_pause, reset_animation, open_animation, reload_textures;
        bool toggle_cursor_lock, reset_viewer, exit;
    } prs_viewer_input;

    /* ViewerControls */
    typedef struct prs_viewer_controls
    {
        float translate_x, translate_y;
        float rotate_x, rotate_y;
        float pan_x, pan_y;
        float zoom;
        float scrub;
        bool play_pause, reset_animation, open_animation, reload_textures;
        bool toggle_help, toggle_cursor_lock, reset_viewer, exit;
    } prs_viewer_controls;

    prs_viewer_controls prs_viewer_poll(const prs_viewer_input* input, bool* help_held);

    /* Of the ViewerStateIO. */
    typedef struct prs_viewer_state
    {
        float position[3];
        float orientation[3][3]; /* aside, up and forward */
        float phase, speed;
        float camera[3];
        float camera_aside[3];
        float camera_up[3];
    } prs_viewer_state;

    void prs_viewer_apply(prs_viewer_state* state, const prs_viewer_controls* controls, float delta,
                          float default_speed);

    typedef struct prs_foot_input
    {
        float forward, back, turn_left, turn_right;
        float up, down, left, right;
        float turbo, slow;
        float mouse_x, mouse_y;
        bool fire, toggle_weapons, reload_magazine, optics;
        bool look_around;
    } prs_foot_input;

    /* VehicleControls */
    typedef struct prs_vehicle_controls
    {
        float throttle, steering, steering_right;
        float pitch, roll, yaw, collective;
        bool fire, toggle_weapons, reload_magazine, lock_target, headlights, optics;
        float look_x, look_y;
        bool look_around, turbo, slow;
    } prs_vehicle_controls;

    prs_vehicle_controls prs_foot_controls(const prs_foot_input* input);

    /* ComboDetector, ResponseCurve and RumbleManager */

    typedef struct prs_combo
    {
        float double_tap_window;
        float hold_threshold;
        float timer;
        float hold_timer;
        int32_t state; /* ComboState */
        bool double_tap;
        bool hold;
    } prs_combo;

    enum
    {
        PRS_COMBO_FRAME,
        PRS_COMBO_PRESS,
        PRS_COMBO_RELEASE,
        PRS_COMBO_RESET
    };

    /* delta is the time since the last frame, in milliseconds, for PRS_COMBO_FRAME. */
    void prs_combo_event(prs_combo* combo, int32_t event, float delta);

    /* kind is a CurveType. */
    float prs_curve_apply(int32_t kind, float dead_zone, float saturation, float exponent, float sensitivity,
                          float position);

    /* RumbleEffect */
    typedef struct prs_rumble_effect
    {
        float begin, end;
        float duration, elapsed;
        bool active;
    } prs_rumble_effect;

    float prs_rumble_effect_evaluate(prs_rumble_effect* effect, float delta);
    void prs_rumble_evaluate(float engine, prs_rumble_effect* effect, float delta, float* left, float* right);

#ifdef __cplusplus
}
#endif
