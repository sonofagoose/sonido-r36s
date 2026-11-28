// Handy Dual-XY — Bitwig Studio Controller Script (API 19)
//
// Pairs with `handy-device` (Black R36S) via `handy-bridge` virtual ALSA/PipeWire port.
//
// Channel 1 (0x80/0x90/0xB0/0xE0):
//   Routed through NoteInput "Handy Keys" -> notes, chords, pitch bend, mod wheel,
//   sustain, and Perform/FX CCs (16-19, 30-37, 71, 74) for instant MIDI Learn.
//
// Channel 16 (0xBF):
//   CC 20-27   Cursor Device Remote Controls 1-8 (absolute 0..127)
//   CC 28      Toggle Cursor Device Enabled (bypass)
//   CC 29      Toggle Plugin/Device Window Open
//   CC 30      Toggle Clip Launcher Overdub
//   CC 31      Toggle Metronome Click
//   CC 102/103 Remote Controls Page Prev / Next
//   CC 104/105 Cursor Device Prev / Next
//   CC 106/107 Cursor Track Prev / Next
//   CC 108     Transport Play / Stop
//   CC 109     Tap Tempo
//
// Two-way SysEx feedback (F0 7D 48 4E <kind> ... F7):
//   0x01 Track Name | 0x02 Device Name | 0x03 Page Info
//   0x04 Param Slot (slot, val, name, 0x00, displayedValue)
//   0x05 Transport (playing, bpm_hi7, bpm_lo7)
//   0x06 (Incoming) Request Full Sync

loadAPI(19);

host.defineController(
   "moth",
   "Handy Dual-XY",
   "0.1",
   "9a6c3e2b-5f44-4d91-9b0d-7d5c2a8e1340"
);
host.defineMidiPorts(1, 1);

host.addDeviceNameBasedDiscoveryPair(["Handy: MIDI"], ["Handy: MIDI"]);
host.addDeviceNameBasedDiscoveryPair(["Handy MIDI"], ["Handy MIDI"]);
host.addDeviceNameBasedDiscoveryPair(["Handy:Handy MIDI"], ["Handy:Handy MIDI"]);
host.addDeviceNameBasedDiscoveryPair(["Handy - Handy MIDI"], ["Handy - Handy MIDI"]);

var midiIn, midiOut, noteIn;
var transport, cursorTrack, cursorDevice, remoteControls;

var state = {
   trackName: "",
   deviceName: "",
   pageNames: [],
   pageIndex: 0,
   playing: false,
   bpm: 120.0,
   params: []
};

for (var i = 0; i < 8; i++) {
   state.params.push({ name: "MACRO " + (i + 1), value: 64, display: "50%" });
}

function toHexByte(n) {
   var v = (n & 0x7F);
   return (v < 16 ? "0" : "") + v.toString(16).toUpperCase();
}

function asciiBytes(str, maxLen) {
   var out = [];
   if (!str) return out;
   var n = Math.min(str.length, maxLen);
   for (var i = 0; i < n; i++) {
      var code = str.charCodeAt(i);
      out.push((code >= 0x20 && code <= 0x7E) ? code : 0x20);
   }
   return out;
}

function sendHandySysex(kind, payloadBytes) {
   if (!midiOut) return;
   var parts = ["F0", "7D", "48", "4E", toHexByte(kind)];
   for (var i = 0; i < payloadBytes.length; i++) {
      parts.push(toHexByte(payloadBytes[i]));
   }
   parts.push("F7");
   midiOut.sendSysex(parts.join(" "));
}

function sendTrack() {
   sendHandySysex(0x01, asciiBytes(state.trackName, 28));
}

function sendDevice() {
   sendHandySysex(0x02, asciiBytes(state.deviceName, 28));
}

function sendPage() {
   var cnt = Math.max(1, state.pageNames.length);
   var idx = Math.max(0, Math.min(state.pageIndex, cnt - 1));
   var name = (state.pageNames[idx] || ("PAGE " + (idx + 1)));
   var bytes = [idx & 0x7F, cnt & 0x7F].concat(asciiBytes(name, 24));
   sendHandySysex(0x03, bytes);
}

function sendParam(slot) {
   var p = state.params[slot];
   var bytes = [slot & 0x7F, p.value & 0x7F]
      .concat(asciiBytes(p.name, 16))
      .concat([0x00])
      .concat(asciiBytes(p.display, 12));
   sendHandySysex(0x04, bytes);
}

function sendTransport() {
   var bpm10 = Math.max(200, Math.min(9999, Math.round(state.bpm * 10)));
   var bytes = [
      state.playing ? 1 : 0,
      (bpm10 >> 7) & 0x7F,
      bpm10 & 0x7F
   ];
   sendHandySysex(0x05, bytes);
}

function sendFullSync() {
   sendTrack();
   sendDevice();
   sendPage();
   for (var i = 0; i < 8; i++) {
      sendParam(i);
   }
   sendTransport();
}

function init() {
   midiIn = host.getMidiInPort(0);
   midiOut = host.getMidiOutPort(0);

   // Channel 1 notes, pitch bend, mod/sustain/perform CCs flow to tracks & MIDI learn
   noteIn = midiIn.createNoteInput(
      "Handy Keys",
      "80????",
      "90????",
      "B0????",
      "E0????"
   );
   noteIn.setShouldConsumeEvents(false);

   midiIn.setMidiCallback(onMidi);
   midiIn.setSysexCallback(onSysex);

   transport = host.createTransport();
   transport.isPlaying().addValueObserver(function (playing) {
      state.playing = !!playing;
      sendTransport();
   });
   transport.tempo().value().addRawValueObserver(function (bpm) {
      state.bpm = bpm;
      sendTransport();
   });
   transport.isClipLauncherOverdubEnabled().markInterested();
   transport.isMetronomeEnabled().markInterested();

   cursorTrack = host.createCursorTrack("HANDY_TRACK", "Handy Track", 0, 0, true);
   cursorTrack.name().addValueObserver(function (name) {
      state.trackName = name || "";
      sendTrack();
   });

   cursorDevice = cursorTrack.createCursorDevice("HANDY_DEVICE", "Handy Device", 0, CursorDeviceFollowMode.FOLLOW_SELECTION);
   cursorDevice.name().addValueObserver(function (name) {
      state.deviceName = name || "";
      sendDevice();
   });
   cursorDevice.isEnabled().markInterested();
   cursorDevice.isWindowOpen().markInterested();

   remoteControls = cursorDevice.createCursorRemoteControlsPage(8);
   remoteControls.pageNames().addValueObserver(function (names) {
      state.pageNames = names || [];
      sendPage();
   });
   remoteControls.selectedPageIndex().addValueObserver(function (idx) {
      state.pageIndex = Math.max(0, idx);
      sendPage();
   });

   for (var i = 0; i < 8; i++) {
      (function (slot) {
         var param = remoteControls.getParameter(slot);
         param.setIndication(true);
         param.name().addValueObserver(function (name) {
            state.params[slot].name = name || ("MACRO " + (slot + 1));
            sendParam(slot);
         });
         param.value().addValueObserver(128, function (val) {
            state.params[slot].value = val & 0x7F;
            sendParam(slot);
         });
         param.displayedValue().addValueObserver(function (disp) {
            state.params[slot].display = disp || "";
            sendParam(slot);
         });
      })(i);
   }

   host.println("Handy Dual-XY initialized (API 19).");
   host.scheduleTask(sendFullSync, 300);
}

function onMidi(status, data1, data2) {
   // Handle Channel 16 control CCs (0xBF)
   if (status !== 0xBF) return;

   if (data1 >= 20 && data1 <= 27) {
      var slot = data1 - 20;
      remoteControls.getParameter(slot).set(data2, 128);
      return;
   }

   if (data2 === 0) return;

   switch (data1) {
      case 28: cursorDevice.isEnabled().toggle(); break;
      case 29: cursorDevice.isWindowOpen().toggle(); break;
      case 30: transport.isClipLauncherOverdubEnabled().toggle(); break;
      case 31: transport.isMetronomeEnabled().toggle(); break;
      case 102: remoteControls.selectPreviousPage(true); break;
      case 103: remoteControls.selectNextPage(true); break;
      case 104: cursorDevice.selectPrevious(); break;
      case 105: cursorDevice.selectNext(); break;
      case 106: cursorTrack.selectPrevious(); break;
      case 107: cursorTrack.selectNext(); break;
      case 108: transport.togglePlay(); break;
      case 109: transport.tapTempo(); break;
   }
}

function onSysex(data) {
   var hex = (data || "").toUpperCase();
   if (hex === "F07D484E06F7") {
      sendFullSync();
   }
}

function flush() {}
function exit() {}
