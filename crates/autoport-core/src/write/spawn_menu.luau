-- Autoport's add-ons: a VISE Menu page with a row that spawns each, and the record of the ones
-- the player has driven (`owned` in this package's vise.storage), which Autoport reads at start.
-- Written by Autoport at every start (crates/autoport-core/src/write/spawn_menu.rs).

local MenuBridge = require("menu_bridge")

local GIVE_UP_S = 5 -- seconds a model may take to load
local KEEP_S = 3 -- seconds the model stays loaded after the game took the request
local AHEAD_M = 6 -- the car goes this far in front of the player
local UP_M = 0.5 -- and this far up
local LOOK_EVERY_S = 1 -- how often the player's car is looked at

local bridge = MenuBridge.new()
local page = bridge:add_menu("autoport_addons", "Autoport add-ons", "Spawn a car Autoport loaded")
local by_hash: { [string]: string } = {}
local wanted: string? = nil
local order: { model: string, phase: string, waited: number }? = nil

for _, a in ADDONS do
    local model = vise.mm3_64(a.id)
    by_hash[model] = a.id
    page:add_action("spawn_" .. a.id, a.name, a.pack, function()
        wanted = model
    end)
end
bridge:sync(true)

local function call(name: string, sig: string, ...: any): any
    local ok, value = pcall(vise.native.call, name, sig, ...)
    return if ok then value else nil
end

local owned: { string } = vise.storage.get("owned") or {}
local since = 0

-- Records the add-on the player is in, once.
local function look(dt: number)
    since += dt
    if since < LOOK_EVERY_S then
        return
    end
    since = 0
    local me = call("PLAYER::PLAYER_PED_ID", "->h")
    local car = me and call("PED::GET_VEHICLE_PED_IS_USING", "h,b->h", me, false)
    if not car or not vise.native.handle_valid(car) then
        return
    end
    local id = by_hash[call("ENTITY::GET_ENTITY_MODEL", "h->u64", car) or ""]
    if id and not table.find(owned, id) then
        table.insert(owned, id)
        vise.storage.set("owned", owned)
    end
end

-- Loads the wanted model, then asks the game's vehicle queue for it in front of the player.
local function spawn(dt: number)
    if order == nil and wanted ~= nil then
        call("STREAMING::REQUEST_MODEL", "u64->", wanted)
        order = { model = wanted, phase = "load", waited = 0 }
        wanted = nil
    end
    local o = order
    if o == nil then
        return
    end
    o.waited += dt
    local function done()
        call("STREAMING::SET_MODEL_AS_NO_LONGER_NEEDED", "u64->", o.model)
        order = nil
    end
    if o.phase == "made" then
        if o.waited > KEEP_S then
            done()
        end
        return
    end
    if not call("STREAMING::HAS_MODEL_LOADED", "u64->b", o.model) then
        if o.waited > GIVE_UP_S then
            vise.log("autoport: " .. by_hash[o.model] .. ": did not load in time")
            done()
        end
        return
    end
    local me = call("PLAYER::PLAYER_PED_ID", "->h")
    local at, x, y, z = pcall(vise.native.call, "ENTITY::GET_ENTITY_COORDS", "h,b->v3", me, true)
    local facing, fx, fy = pcall(vise.native.call, "ENTITY::GET_ENTITY_FORWARD_VECTOR", "h->v3", me)
    if not (at and facing) then
        done()
        return
    end
    local taken = call("VISE::_CREATE_VEHICLE", "u64,v3,f32->i32", o.model,
        x + fx * AHEAD_M, y + fy * AHEAD_M, z + UP_M, math.atan2(-fx, fy))
    if taken == 0 then
        return -- the queue is busy: ask again on the next tick
    end
    if taken == 1 then
        o.phase, o.waited = "made", 0
        return
    end
    vise.log("autoport: " .. by_hash[o.model] .. ": refused by the game")
    done()
end

vise.on_tick(function(dt: number)
    bridge:poll()
    if not vise.native.available() then
        return
    end
    look(dt)
    spawn(dt)
end)
