-- Autoport's cars' own engine sound: ENGINES above, by the 64-bit model code
-- ENTITY::GET_ENTITY_MODEL gives, holds each model's RPM loops (files of this package's assets/),
-- the RPM each was recorded at, the reference RPM and the volume; VISE's audio library plays them
-- on the player's vehicle of that model, in place of the game's engine. EFFECTS holds the effects
-- a model has: pops and a turbo sigh when the throttle lifts after a pull, a start on entering at rest.
-- What this VISE lacks is logged once and left out.
-- Written by Autoport at every start (crates/autoport-core/src/write/engine_sound.rs), after Hazey
-- Car Loader 2.0's sound.ps1 (SetAudio) and effects.luau (by hazey,
-- https://github.com/RandomNoob402/Hazey-Car-Loader-2.0).

local NEAR = 2.0 -- metres within which the engine is heard at full volume
local FAR = 55.0 -- metres past which it is not heard
local LONGEST_FRAME = 0.15 -- seconds; a longer frame (a pause, a load) starts the effects over
local AT_REST = 1 -- metres a second below which entering plays the start
local SLOWEST = 10 -- metres a second below which no pull counts
local HARDEST = 28 -- metres a second per second past which the speed jumped (a crash, a teleport)
local PULLING = 0.7 -- acceleration of a pull
local LIFTING = -0.24 -- deceleration of a lift
local PULL_S = 0.37 -- seconds of pull before a lift pops
local LIFT_S = 0.23 -- seconds of lift that pop
local QUIET_S = 1.1 -- seconds between two pops

local Audio = require("audio")
local audio = vise.audio
if type(audio) ~= "table" or type(audio.engine_bind) ~= "function"
    or type(Audio.register_model_engine) ~= "function" then
    vise.log("autoport: engine sound: left out; this VISE has no vise.audio.engine_bind")
    return
end
for model, e in ENGINES do
    if not Audio.register_model_engine(model, {
        loops = e.loops, ref_rpm = e.ref_rpm, volume = e.volume, near = NEAR, far = FAR,
    }) then
        vise.log("autoport: engine sound: " .. model .. " left out; VISE's audio library refused it")
    end
end

local previous, speed, pulling, pending, wait, count = nil, 0, 0, 0, 0, 0
local function reset(car, v)
    previous, speed, pulling, pending, wait, count = car, v, 0, 0, 0, 0
end

local function effects()
    local call = vise.native.call
    local dt = call("MISC::GET_FRAME_TIME", "->f32")
    local ped = call("PLAYER::PLAYER_PED_ID", "->h")
    local car = call("PED::GET_VEHICLE_PED_IS_USING", "h,b->h", ped, false)
    if not car or car == 0 or dt <= 0 or dt > LONGEST_FRAME then
        reset(nil, 0)
        return
    end
    local hash = call("ENTITY::GET_ENTITY_MODEL", "h->u64", car)
    local fx = EFFECTS["0x" .. string.upper(string.sub(hash, 3))]
    if not fx then
        reset(nil, 0)
        return
    end
    local v = call("ENTITY::GET_ENTITY_SPEED", "h->f32", car)
    if car ~= previous then
        reset(car, v)
        if fx.start and v < AT_REST then
            audio.play(fx.start)
        end
        return
    end
    local accel = (v - speed) / dt
    speed = v
    wait = math.max(0, wait - dt)
    if v < SLOWEST or wait > 0 or math.abs(accel) > HARDEST then
        pulling, pending = 0, 0
        return
    end
    if accel > PULLING then
        pulling = math.min(1, pulling + dt)
        pending = 0
    elseif pulling > PULL_S and accel < LIFTING then
        pending += dt
        if pending > LIFT_S then
            local choices = {}
            for _, key in { "pop1", "pop2", "pop3" } do
                if fx[key] then
                    table.insert(choices, fx[key])
                end
            end
            pulling, pending, wait = 0, 0, QUIET_S
            if fx.turbo then
                audio.play(fx.turbo)
            end
            if #choices > 0 then
                audio.play(choices[1 + count % #choices])
                count += 1
            end
        end
    else
        pending = 0
        pulling = math.max(0, pulling - dt)
    end
end

local with_effects = next(EFFECTS) ~= nil
if with_effects and type(audio.play) ~= "function" then
    vise.log("autoport: engine sound: effects left out; this VISE has no vise.audio.play")
    with_effects = false
end
vise.on_tick(function()
    Audio.tick_player_engine()
    if with_effects then
        local ok = pcall(effects)
        if not ok then
            with_effects = false
            vise.log("autoport: engine sound: effects left out; a call of this VISE failed")
        end
    end
end)
