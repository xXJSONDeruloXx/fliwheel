// Device housings: the iPod classic's white and black, the screen alone, and every iPod nano
// colour Apple sold, generation by generation. Each colour is the anodised shell's light and
// shadow tone, its click wheel (white on the coloured nanos, dark on the black, graphite,
// slate and space grey ones) and the wheel's label colour.
"use strict";
(function () {
  const W = ["#fbfbfa", "#cfd0cd", "#9a9c9f"]; // a white wheel and its grey labels
  const D = ["#2a2b2e", "#121314", "#c9cbce"]; // a dark wheel and its light labels
  // [id, name, shell light, shell dark, wheel]
  const groups = [
    ["iPod", [
      ["white", "White", "#f4f4f2", "#d9dad7", W],
      ["black", "Black", "#3b3d41", "#1d1e21", D],
      ["screen", "Screen Only", null, null, null],
    ]],
    ["iPod nano (1st generation)", [
      ["nano1-white", "White", "#f6f6f4", "#dcdcd9", W],
      ["nano1-black", "Black", "#2e2f32", "#141517", D],
    ]],
    ["iPod nano (2nd generation)", [
      ["nano2-silver", "Silver", "#dfe1e3", "#b6b9bd", W],
      ["nano2-pink", "Pink", "#f4b2cb", "#d97fa4", W],
      ["nano2-green", "Green", "#b4da77", "#83b346", W],
      ["nano2-blue", "Blue", "#8fcaec", "#4f9fd1", W],
      ["nano2-black", "Black", "#2e2f32", "#141517", D],
      ["nano2-red", "(PRODUCT) RED", "#d8232f", "#a2141d", W],
    ]],
    ["iPod nano (3rd generation)", [
      ["nano3-silver", "Silver", "#dadcde", "#b2b5b9", W],
      ["nano3-black", "Black", "#2c2d30", "#131416", D],
      ["nano3-blue", "Blue", "#86c3e3", "#4b95c3", W],
      ["nano3-green", "Green", "#aad37b", "#77a947", W],
      ["nano3-pink", "Pink", "#f2b4cb", "#d5809f", W],
      ["nano3-red", "(PRODUCT) RED", "#cc2230", "#97141d", W],
    ]],
    ["iPod nano (4th generation)", [
      ["nano4-silver", "Silver", "#dcdee0", "#b4b7bb", W],
      ["nano4-black", "Black", "#2c2d30", "#131416", D],
      ["nano4-purple", "Purple", "#9b78c0", "#6c4b96", W],
      ["nano4-blue", "Blue", "#5d98da", "#3169b0", W],
      ["nano4-green", "Green", "#71ba55", "#448c32", W],
      ["nano4-yellow", "Yellow", "#f5dd58", "#d7b52b", W],
      ["nano4-orange", "Orange", "#f5a24a", "#d6761d", W],
      ["nano4-pink", "Pink", "#f17cae", "#d04a86", W],
      ["nano4-red", "(PRODUCT) RED", "#d22231", "#9c131d", W],
    ]],
    ["iPod nano (5th generation)", [
      ["nano5-silver", "Silver", "#dfe1e3", "#b2b5b9", W],
      ["nano5-black", "Black", "#2a2b2e", "#111214", D],
      ["nano5-purple", "Purple", "#8a5ec0", "#57338d", W],
      ["nano5-blue", "Blue", "#3d8cd8", "#1c5ea8", W],
      ["nano5-green", "Green", "#5cb847", "#308628", W],
      ["nano5-yellow", "Yellow", "#f4d741", "#d3af19", W],
      ["nano5-orange", "Orange", "#f48e34", "#d06212", W],
      ["nano5-pink", "Pink", "#f06aa5", "#ca3e7b", W],
      ["nano5-red", "(PRODUCT) RED", "#d1202e", "#99111b", W],
    ]],
    ["iPod nano (6th generation)", [
      ["nano6-graphite", "Graphite", "#55575b", "#2f3033", D],
      ["nano6-silver", "Silver", "#dcdee1", "#b8bbbf", W],
      ["nano6-blue", "Blue", "#4a8fcf", "#2562a2", W],
      ["nano6-green", "Green", "#78bd57", "#4b9031", W],
      ["nano6-orange", "Orange", "#f29447", "#cd651b", W],
      ["nano6-pink", "Pink", "#ee79ab", "#c94b83", W],
      ["nano6-red", "(PRODUCT) RED", "#cc2231", "#96131c", W],
    ]],
    ["iPod nano (7th generation)", [
      ["nano7-slate", "Slate", "#484a4f", "#26282c", D],
      ["nano7-silver", "Silver", "#e0e2e4", "#bdc0c4", W],
      ["nano7-pink", "Pink", "#f487b7", "#d55892", W],
      ["nano7-yellow", "Yellow", "#f7df5d", "#dcbd2c", W],
      ["nano7-blue", "Blue", "#4aaae3", "#1f7fc0", W],
      ["nano7-green", "Green", "#86d26c", "#55ad3e", W],
      ["nano7-purple", "Purple", "#a584dc", "#7757b9", W],
      ["nano7-red", "(PRODUCT) RED", "#cf2332", "#9a141e", W],
      ["nano7-spacegray", "Space Gray", "#5d6065", "#36383c", D],
      ["nano7-gold", "Gold", "#eedcc0", "#cfb28d", W],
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
