// mods/anti-eval game slot. Runs in every player VM, the clean twin's too, before the runtime and before any player
// code, so what it holds on to here a bot cannot reach or change later.
//
// 1. Math.random. The real run and its clean twin must draw the same numbers, or a bot that builds code from random
//    numbers would compile different sources in the two for no reason. Every tick's stream starts from that tick's
//    number (mulberry32), the same in both.
//
// 2. WebAssembly. A module compiled from bytes is code as much as an eval source is. Every compile copies the bytes,
//    then evals a marker naming the copy's hash, which the twin check meets like any other source: bytes only the real
//    run had leave the marker nullified, and the compile throws. The copy is what gets compiled, so the bytes cannot
//    change between the check and the compile, and nothing here reads through a prototype a bot may have replaced.
(function (G) {
    'use strict';
    var imul = Math.imul, apply = Reflect.apply, construct = Reflect.construct, getProto = Object.getPrototypeOf;
    var getOwn = Object.getOwnPropertyDescriptor, define = Object.defineProperty;

    // ---- 1 ----
    var tick = NaN, state = 0;
    define(Math, 'random', {
        configurable: true,
        writable: true,
        value: function random() {
            var t = typeof Game === 'object' && Game !== null ? +Game.time : 0;
            if (t !== tick) {
                tick = t;
                state = imul(t | 0, 0x9e3779b1) ^ 0x2545f491;
            }
            state = (state + 0x6d2b79f5) | 0;
            var x = imul(state ^ (state >>> 15), 1 | state);
            x = (x + imul(x ^ (x >>> 7), 61 | x)) ^ x;
            return ((x ^ (x >>> 14)) >>> 0) / 4294967296;
        }
    });

    // ---- 2 ----
    var W = G.WebAssembly;
    if (!W) return;
    var check = G.eval; // called indirectly: the marker still goes through V8's code generation check
    var U8 = Uint8Array, setBytes = U8.prototype.set, Module0 = W.Module, compile0 = W.compile, instantiate0 = W.instantiate;
    var rejected = Promise.reject.bind(Promise);
    var typed = getProto(U8.prototype);
    var getter = function (o, k) { return getOwn(o, k).get; };
    var taBuffer = getter(typed, 'buffer'), taOffset = getter(typed, 'byteOffset'), taLength = getter(typed, 'byteLength');
    var dvBuffer = getter(DataView.prototype, 'buffer'), dvOffset = getter(DataView.prototype, 'byteOffset'), dvLength = getter(DataView.prototype, 'byteLength');

    // A copy of a BufferSource's bytes, through the getters held above.
    function copyOf(source) {
        var view;
        try {
            view = new U8(apply(taBuffer, source, []), apply(taOffset, source, []), apply(taLength, source, []));
        } catch (e) {
            try {
                view = new U8(apply(dvBuffer, source, []), apply(dvOffset, source, []), apply(dvLength, source, []));
            } catch (e2) {
                view = new U8(source); // an ArrayBuffer; anything else compiles to the error V8 gives it
            }
        }
        var copy = new U8(view.length);
        apply(setBytes, copy, [view]);
        return copy;
    }

    // `copyOf(source)`, if the twin check lets these bytes be compiled.
    function cleared(source) {
        var bytes = copyOf(source), a = 0x811c9dc5, b = 0x9747b28c;
        for (var i = 0; i < bytes.length; i++) {
            a = imul(a ^ bytes[i], 0x01000193);
            b = imul(b ^ bytes[i], 0x5bd1e995);
        }
        var marker = '/* anti-eval: WebAssembly module ' + (a >>> 0).toString(16) + (b >>> 0).toString(16) + ' of ' + bytes.length + ' bytes */ 1';
        if (check(marker) !== 1) {
            throw new EvalError("anti-eval: this WebAssembly module came from another player's data");
        }
        return bytes;
    }

    var Module = function Module(bytes) {
        if (new.target === undefined) throw new TypeError("WebAssembly.Module must be invoked with 'new'");
        return construct(Module0, [cleared(bytes)], new.target === Module ? Module0 : new.target);
    };
    Module.prototype = Module0.prototype;
    define(Module0.prototype, 'constructor', {configurable: true, writable: true, value: Module});
    ['exports', 'imports', 'customSections'].forEach(function (k) {
        define(Module, k, {configurable: true, writable: true, value: Module0[k]});
    });

    function compile(bytes) {
        try {
            return apply(compile0, W, [cleared(bytes)]);
        } catch (e) {
            return rejected(e);
        }
    }

    function instantiate(source, imports) {
        try {
            var input = source instanceof Module0 ? source : cleared(source);
            return apply(instantiate0, W, arguments.length > 1 ? [input, imports] : [input]);
        } catch (e) {
            return rejected(e);
        }
    }

    define(W, 'Module', {configurable: true, writable: true, value: Module});
    define(W, 'compile', {configurable: true, writable: true, value: compile});
    define(W, 'instantiate', {configurable: true, writable: true, value: instantiate});
    // No streaming source exists here, and these would be compiles the check above does not see.
    delete W.compileStreaming;
    delete W.instantiateStreaming;
})(globalThis);
