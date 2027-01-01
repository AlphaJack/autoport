-- The scripts car packs ship for VISE (scripts/<name>.luau in VISE's flat layout), run from this
-- package: each is a module of it, scripts/lib/autoport_pack_<folder>_<n>.luau, whose first line
-- takes its `vise` from view("<folder>"). Through that view, the rest being VISE's own:
--   a sound path below the pack's scripts/ folder (vise.audio.play, play_at, engine_bind loops)
--     names the pack's copy, @/assets/<folder>/<path>: a package script's plain path would name
--     VISE's own scripts/ folder;
--   its storage keys are <folder>/<key>: the package's modules share one storage file, where a
--     flat script has its own;
--   its tick and unload handlers run from one of each per pack, as VISE takes 8 per script; one
--     that fails is logged and stopped alone, as VISE does.
-- run() requires each module, and logs one that fails to load.
-- Written by Autoport at every start (crates/autoport-core/src/write/pack_script.rs).

local real = vise
local M = {}

-- Runs each handler of `list` with `...`; one that fails is logged and dropped.
local function each(folder: string, what: string, list: { any }, ...)
    local i = 1
    while i <= #list do
        local ok, err = pcall(list[i], ...)
        if ok then
            i += 1
        else
            real.log("autoport: pack script " .. folder .. ": a " .. what .. " handler stopped; " .. tostring(err))
            table.remove(list, i)
        end
    end
end

-- What a pack registers its handlers of one kind with: it keeps each, and at the first puts in one
-- of VISE's (`register`) that runs them all.
local function handlers(folder: string, what: string, register: any): (any) -> ()
    local list = {}
    return function(f: any)
        if #list == 0 then
            register(function(...)
                each(folder, what, list, ...)
            end)
        end
        table.insert(list, f)
    end
end

-- The sound calls with their paths named below `root`.
local function sounds(audio: any, root: string): any
    local function at(path: any): any
        if type(path) == "string" and string.sub(path, 1, 2) ~= "@/" then
            return root .. path
        end
        return path
    end
    local function loops(spec: any): any
        if type(spec) ~= "table" or type(spec.loops) ~= "table" then
            return spec
        end
        local copy = table.clone(spec)
        copy.loops = {}
        for i, loop in spec.loops do
            local l = if type(loop) == "table" then table.clone(loop) else loop
            if type(l) == "table" then
                l.path = at(l.path)
            end
            copy.loops[i] = l
        end
        return copy
    end
    return setmetatable({
        play = function(path: any, ...)
            return audio.play(at(path), ...)
        end,
        play_at = function(path: any, ...)
            return audio.play_at(at(path), ...)
        end,
        engine_bind = function(vehicle: any, spec: any, ...)
            return audio.engine_bind(vehicle, loops(spec), ...)
        end,
    }, { __index = audio })
end

-- The storage calls with their keys put below `prefix`.
local function kept(storage: any, prefix: string): any
    local function own(): { string }
        local out = {}
        local ok, all = pcall(storage.keys)
        if ok and type(all) == "table" then
            for _, k in all do
                if type(k) == "string" and string.sub(k, 1, #prefix) == prefix then
                    table.insert(out, string.sub(k, #prefix + 1))
                end
            end
        end
        return out
    end
    return setmetatable({
        get = function(key: any, ...)
            return storage.get(prefix .. key, ...)
        end,
        set = function(key: any, ...)
            return storage.set(prefix .. key, ...)
        end,
        remove = function(key: any, ...)
            return storage.remove(prefix .. key, ...)
        end,
        keys = own,
        clear = function()
            for _, k in own() do
                storage.remove(prefix .. k)
            end
        end,
    }, { __index = storage })
end

-- VISE as the pack in `folder` sees it.
function M.view(folder: string): any
    local v: any = {
        on_tick = handlers(folder, "tick", real.on_tick),
        on_unload = handlers(folder, "unload", real.on_unload),
    }
    if type(real.audio) == "table" then
        v.audio = sounds(real.audio, "@/assets/" .. folder .. "/")
    end
    if type(real.storage) == "table" then
        v.storage = kept(real.storage, folder .. "/")
    end
    return setmetatable(v, { __index = real })
end

-- Requires each of `modules` (names below scripts/lib/), each on its own.
function M.run(modules: { string })
    for _, name in modules do
        local ok, err = pcall(require, "@/" .. name)
        if not ok then
            real.log("autoport: pack script " .. name .. ": left out; " .. tostring(err))
        end
    end
end

return M
