// Device housings: the iPod classic's white and black, the screen alone, and every iPod nano
// colour Apple sold, generation by generation. Each colour is the anodised shell's light and
// shadow tone, its click wheel (white on the coloured nanos, dark on the black, graphite,
// slate and space grey ones) and the wheel's label colour.
"use strict";
(function () {
  const W = ["#fbfbfa", "#cfd0cd", "#9a9c9f"]; // a white wheel and its grey labels
  const D = ["#2a2b2e", "#121314", "#c9cbce"]; // a dark wheel and its light labels
  const G = ["#e6e7e8", "#bbbdc0", "#8a8d91"]; // the 2nd generation's light grey wheel
  // [id, name, shell light, shell dark, wheel]
  const groups = [
    ["iPod", [
      ["white", "White", "#f4f4f2", "#d9dad7", W],
      ["black", "Black", "#3b3d41", "#1d1e21", D],
      ["screen", "Screen Only", null, null, null],
    ]],
    // 1st generation (2005): white or black plastic front, chrome back; the wheel matches.
    ["iPod nano (1st generation)", [
      ["nano1-white", "White", "#f4f4f2", "#dcdcd9", W],
      ["nano1-black", "Black", "#2a2a2b", "#141415", D],
    ]],
    // 2nd generation (2006): anodised aluminium; a light grey wheel, black on the black one.
    // (PRODUCT) RED came in October 2006.
    ["iPod nano (2nd generation)", [
      ["nano2-silver", "Silver", "#d4d5d7", "#a9abae", G],
      ["nano2-pink", "Pink", "#eeb2cc", "#d283a7", G],
      ["nano2-green", "Green", "#a8d47c", "#7aac4d", G],
      ["nano2-blue", "Blue", "#82bfe6", "#4f95c6", G],
      ["nano2-black", "Black", "#2a2a2b", "#141415", D],
      ["nano2-red", "(PRODUCT) RED", "#c8102e", "#930a20", G],
    ]],
    // 3rd generation (2007): aluminium front, steel back; white wheel, black on black.
    // Pink came in January 2008.
    ["iPod nano (3rd generation)", [
      ["nano3-silver", "Silver", "#d6d7d9", "#adafb2", W],
      ["nano3-black", "Black", "#2a2a2b", "#141415", D],
      ["nano3-blue", "Blue", "#97cde9", "#5fa2c9", W],
      ["nano3-green", "Green", "#b1e0bd", "#7cbb8c", W],
      ["nano3-red", "(PRODUCT) RED", "#c41e3a", "#901428", W],
      ["nano3-pink", "Pink", "#f2afc7", "#d47d9e", W],
    ]],
    // 4th generation (2008): curved matte aluminium, nine colours.
    ["iPod nano (4th generation)", [
      ["nano4-silver", "Silver", "#d4d5d7", "#acaeb1", W],
      ["nano4-black", "Black", "#262627", "#111112", D],
      ["nano4-purple", "Purple", "#8f62bc", "#633b8f", W],
      ["nano4-blue", "Blue", "#59a8dd", "#2e79b0", W],
      ["nano4-green", "Green", "#80c447", "#549a25", W],
      ["nano4-yellow", "Yellow", "#f2d740", "#d1b11a", W],
      ["nano4-orange", "Orange", "#f08d31", "#c9640f", W],
      ["nano4-pink", "Pink", "#ec74a9", "#c9487f", W],
      ["nano4-red", "(PRODUCT) RED", "#c8102e", "#930a20", W],
    ]],
    // 5th generation (2009): the same nine, polished glossy aluminium and deeper hues.
    ["iPod nano (5th generation)", [
      ["nano5-silver", "Silver", "#d8d9db", "#aaacaf", W],
      ["nano5-black", "Black", "#232324", "#0f0f10", D],
      ["nano5-purple", "Purple", "#7d42ab", "#52237a", W],
      ["nano5-blue", "Blue", "#3384cc", "#1b5a9c", W],
      ["nano5-green", "Green", "#60b836", "#3a8a1a", W],
      ["nano5-yellow", "Yellow", "#f5d92e", "#d4b00c", W],
      ["nano5-orange", "Orange", "#ef6f21", "#c44a08", W],
      ["nano5-pink", "Pink", "#e65593", "#bc2e6a", W],
      ["nano5-red", "(PRODUCT) RED", "#c8102e", "#930a20", W],
    ]],
    // 6th generation (2010): the square Multi-Touch nano, aluminium with no click wheel of its
    // own; the wheel here is the app's, white, or dark on graphite.
    ["iPod nano (6th generation)", [
      ["nano6-silver", "Silver", "#cfd0d2", "#a6a8ab", W],
      ["nano6-graphite", "Graphite", "#4d4f52", "#2c2d2f", D],
      ["nano6-blue", "Blue", "#4292d1", "#2064a3", W],
      ["nano6-green", "Green", "#70c144", "#479523", W],
      ["nano6-orange", "Orange", "#f18027", "#c9580b", W],
      ["nano6-pink", "Pink", "#e95a9c", "#c03272", W],
      ["nano6-red", "(PRODUCT) RED", "#c8102e", "#930a20", W],
    ]],
    // 7th generation (2012): aluminium unibody, a black glass front on slate and space gray,
    // white on the rest. Space Gray replaced slate in September 2013; in July 2015 gold came,
    // pink and blue changed shade, and yellow, green and purple went.
    ["iPod nano (7th generation)", [
      ["nano7-slate", "Slate", "#3e4043", "#222325", D],
      ["nano7-silver", "Silver", "#dadbdd", "#b1b3b6", W],
      ["nano7-pink", "Pink", "#f175a4", "#cc4a7c", W],
      ["nano7-yellow", "Yellow", "#f6de40", "#d6ba17", W],
      ["nano7-blue", "Blue", "#45b8e7", "#1a8cc0", W],
      ["nano7-green", "Green", "#90d44f", "#64ab2a", W],
      ["nano7-purple", "Purple", "#935fc9", "#6838a0", W],
      ["nano7-red", "(PRODUCT) RED", "#c8102e", "#930a20", W],
      ["nano7-spacegray", "Space Gray", "#5c5e61", "#36383a", D],
      ["nano7-gold", "Gold (2015)", "#e6cfaa", "#c7a97c", W],
      ["nano7-pink2015", "Pink (2015)", "#e8478c", "#bd2363", W],
      ["nano7-blue2015", "Blue (2015)", "#2e80d4", "#1457a6", W],
    ]],
  ];
  const list = [];
  for (const [group, items] of groups) {
    for (const [id, name, a, b, wheel] of items) {
      list.push({ id, name, group, a, b, wheel: wheel && wheel[0], wheelEdge: wheel && wheel[1],
        label: wheel && wheel[2], dark: wheel === D,
        title: group === "iPod" ? name : `nano ${group.match(/\((\d)/)[1]}G ${name}` });
    }
  }
  window.FLIWHEEL_HOUSINGS = { groups: groups.map(([g, items]) => [g, items.map((i) => i[0])]), list,
    get: (id) => list.find((h) => h.id === id) || list[0] };
})();
