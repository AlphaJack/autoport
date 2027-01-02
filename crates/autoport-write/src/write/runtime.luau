-- What Autoport's cars do as the game runs, beyond their rows and files: CARS above, by the
-- 64-bit model code ENTITY::GET_ENTITY_MODEL gives, says for each model
--   dents: the share of each new dent that shows (vise.vehicle.durability), or nil for the game's
--   keep: whether every breakable piece stays on in a crash (VISE::_SET_ENTITY_CAN_BREAK)
-- Each vehicle is handled once, when a look at the vehicle pool (every SCAN_S seconds) first finds
-- it. What this VISE lacks is logged once and left out.
-- Written by Autoport at every start (crates/autoport-core/src/write/runtime.rs), after Valet's
-- dents.h and keep.h (H4zeyaf, https://github.com/H4zeyaf/Valet).

local SCAN_S = 1 -- seconds between two looks at the vehicle pool
local MOST = 1024 -- vehicles one look takes at most
local VEHICLES = 1 -- the vehicle pool, for VISE::_POOL_SNAPSHOT
local SNAPSHOT = "VISE::_POOL_SNAPSHOT"
local SNAPSHOT_AT = "VISE::_POOL_SNAPSHOT_AT"
local CAN_BREAK = "VISE::_SET_ENTITY_CAN_BREAK"
-- what set_vehicle_dent_scale answers for one vehicle gone, not for this VISE
local ONE_VEHICLE = { vehicle_unresolved = true, invalid_vehicle = true }

local POOL = "dents and kept parts" -- what the look at the vehicle pool is for

local handled: { [string]: boolean } = {}
local since = SCAN_S
local off: { [string]: boolean } = {}
local wanted = { dents = false, keep = false }
for _, c in CARS do
    wanted.dents = wanted.dents or c.dents ~= nil
    wanted.keep = wanted.keep or c.keep
end

-- Whether nothing is left to do: what the cars want is done or this VISE lacks it.
local function idle(): boolean
    return off[POOL] or ((off.dents or not wanted.dents) and (off.keep or not wanted.keep))
end

local function left_out(what: string, why: string)
    if not off[what] then
        off[what] = true
        vise.log("autoport: " .. what .. ": left out; " .. why)
    end
end

-- Whether this VISE offers the native `name`; true when it cannot say.
local function offers(name: string): boolean
    local resolve = vise.native.resolve
    if type(resolve) ~= "function" then
        return true
    end
    local ok, hash = pcall(resolve, name)
    return ok and hash ~= nil
end

local function dents(car: string, scale: number)
    if off.dents then
        return
    end
    local v = vise.vehicle
    local d = if type(v) == "table" then v.durability else nil
    if type(d) ~= "table" or type(d.set_vehicle_dent_scale) ~= "function" then
        left_out("dents", "this VISE has no vise.vehicle.durability.set_vehicle_dent_scale")
        return
    end
    local ok, set, why = pcall(d.set_vehicle_dent_scale, car, scale)
    if not ok then
        left_out("dents", tostring(set))
    elseif not set and not ONE_VEHICLE[why] then
        left_out("dents", "VISE answered " .. tostring(why))
    end
end

local function keep(car: string)
    if off.keep then
        return
    end
    if not offers(CAN_BREAK) then
        left_out("keep", "this VISE has no " .. CAN_BREAK)
        return
    end
    local ok, err = pcall(vise.native.call, CAN_BREAK, "h,b->i32", car, false)
    if not ok then
        left_out("keep", tostring(err))
    end
end

-- One look at the vehicle pool: each vehicle not handled yet, by its model; those gone forgotten.
local function scan()
    if not (offers(SNAPSHOT) and offers(SNAPSHOT_AT)) then
        left_out(POOL, "this VISE has no " .. SNAPSHOT)
        return
    end
    local ok, count = pcall(vise.native.call, SNAPSHOT, "i32->i32", VEHICLES)
    if not ok or type(count) ~= "number" then
        left_out(POOL, tostring(count))
        return
    end
    local now: { [string]: boolean } = {}
    for i = 0, math.min(count, MOST) - 1 do
        local got, car = pcall(vise.native.call, SNAPSHOT_AT, "i32,i32->h", VEHICLES, i)
        if got and type(car) == "string" then
            if handled[car] then
                now[car] = true
            else
                local known, model = pcall(vise.native.call, "ENTITY::GET_ENTITY_MODEL", "h->u64", car)
                now[car] = known
                local wants = if known then CARS[model] else nil
                if wants ~= nil and wants.dents ~= nil then
                    dents(car, wants.dents)
                end
                if wants ~= nil and wants.keep then
                    keep(car)
                end
            end
        end
    end
    handled = now
end

vise.on_tick(function(dt: number)
    since += dt
    if since < SCAN_S or idle() or not vise.native.available() then
        return
    end
    since = 0
    scan()
end)
