#pragma once

#include <PoseidonRs/WorldSim.h>
#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct PrsManLipInfoItem
    {
        float time;
        int32_t phase;
    } PrsManLipInfoItem;

    void prs_gearbox_change_gear_up(int32_t* gear_wanted, int32_t* gear_change_time_ms, int32_t glob_time_ms,
                                    int32_t gear, float time);

    void prs_gearbox_change_gear_down(int32_t* gear_wanted, int32_t* gear_change_time_ms, int32_t glob_time_ms,
                                      int32_t gear, float time);

    bool prs_gearbox_change(const float* gears, int32_t gear_count, int32_t* gear, int32_t* gear_wanted,
                            int32_t* gear_change_time_ms, int32_t glob_time_ms, float speed_size);

    /* Returns 1 if shifted, 0 if unchanged, -1 if no matching gear exists. */
    int32_t prs_gearbox_neutral(const float* gears, int32_t gear_count, int32_t* gear);
    int32_t prs_gearbox_reverse(const float* gears, int32_t gear_count, int32_t* gear);
    int32_t prs_gearbox_forward(const float* gears, int32_t gear_count, int32_t* gear);

    bool prs_lip_get_phase_int(const PrsManLipInfoItem* items, int32_t item_count, int32_t* current, float freq,
                               int32_t start_ms, int32_t now_ms, int32_t* phase);

    float prs_lip_get_phase_float(const PrsManLipInfoItem* items, int32_t item_count, int32_t* current, float freq,
                                  int32_t start_ms, int32_t now_ms, float frame, float inv_frame);

    bool prs_should_transfer_network_tank_turret_state(bool sending, bool local_crew_controls_turret);

    void prs_build_commander_tank_turret_stabilization_frame(bool commander_turret_on_main_turret,
                                                             const PrsMat3* new_body_frame,
                                                             const PrsMat4* main_turret_transform, PrsMat3* out);

    float prs_tank_exhaust_size(float mass);
    bool prs_tank_brake_lights_on(int32_t last_pilot_brake_ms, int32_t time_ms);

    typedef struct PrsStepTrackAlphaResult
    {
        float alpha;
        bool should_delete;
    } PrsStepTrackAlphaResult;

    PrsStepTrackAlphaResult prs_step_track_alpha(float alpha, bool is_shadow_vehicle, float delta_t, float inv_ttl);
    uint8_t prs_track_alpha_to_byte(float alpha);

    typedef struct PrsTankExhaustParams
    {
        float alpha;
        float density;
        float speed_scale;
        float color_scale;
    } PrsTankExhaustParams;

    float prs_tank_steer_ahead(float base_val, bool can_float, bool water_contact, bool land_contact);
    float prs_tank_precision(float base_val, bool can_float, bool water_contact);
    void prs_tank_exhaust_params(float thrust, float thrust_wanted, float dammage, bool gear_sound, float exhaust_size,
                                 PrsTankExhaustParams* out);
    float prs_track_step_sim_precision(float track_time_to_live);
    bool prs_track_step_flip_quad_winding(float normal_y, int32_t verts[4]);

    void prs_parachute_body_friction(const float speed[3], float open, float out[3]);
    void prs_seagull_body_friction(const float o_speed[3], float out[3]);
    void prs_seagull_wing_up_force(const float o_speed[3], float coef, float wing_dive, float out[3]);

    void prs_world_helicopter_body_friction(const float speed[3], float rotor_eff, bool large, float out[3]);
    void prs_world_helicopter_rotor_up_force(const float speed[3], float coef, float alt, float out[3]);
    float prs_world_airplane_up_force(float speed, float aoa, float max_speed);
    void prs_world_car_friction(const float speed[3], float mass, float out[3]);
    void prs_world_motorcycle_friction(const float speed[3], float mass, float out[3]);

    void prs_world_tank_friction(const float speed[3], float mass, float out[3]);
    void prs_world_tank_land_friction_force(const float f_speed[3], bool brake_friction, float out[3]);
    void prs_world_tank_land_moved_friction_force(const float speed[3], bool has_texture, float roughness,
                                                  bool brake_friction, float out[3]);
    void prs_world_tank_add_friction(const float force[3], const float friction[3], float out[3]);
    void prs_world_ship_drag_friction(const float speed[3], float mass, float out[3]);
    void prs_world_ship_drag_force(const float speed[3], float mass, float out[3]);

#ifdef __cplusplus
} // extern "C"
#endif
