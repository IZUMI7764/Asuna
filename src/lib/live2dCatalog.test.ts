import { describe, expect, it } from "vitest";
import {
  compactCatalogForPrompt,
  computeLive2DStudioId,
  extractLive2DCatalog,
  normalizeExpressionStem,
} from "./live2dCatalog";

function createFakeModel() {
  const params = [
    { id: "ParamEyeLOpen", min: 0, max: 1, def: 1, val: 1 },
    { id: "ParamBrowLY", min: -1, max: 1, def: 0, val: 0 },
    { id: "ParamMouthOpenY", min: 0, max: 1, def: 0, val: 0 },
    { id: "ParamAngleX", min: -30, max: 30, def: 0, val: 0 },
    { id: "ParamBodyAngleX", min: -10, max: 10, def: 0, val: 0 },
    { id: "ParamArmL", min: -1, max: 1, def: 0, val: 0 },
    { id: "ParamHairFront", min: -1, max: 1, def: 0, val: 0 },
    { id: "ParamGlasses", min: 0, max: 1, def: 0, val: 0 },
    { id: "ParamCustomSwitch", min: 0, max: 1, def: 0, val: 0 },
  ];
  const parts = [{ id: "PartGlasses", opacity: 0 }];

  return {
    internalModel: {
      coreModel: {
        getParameterCount: () => params.length,
        getParameterId: (i: number) => params[i].id,
        getParameterMinimumValue: (i: number) => params[i].min,
        getParameterMaximumValue: (i: number) => params[i].max,
        getParameterDefaultValue: (i: number) => params[i].def,
        getParameterValueByIndex: (i: number) => params[i].val,
        getPartCount: () => parts.length,
        getPartId: (i: number) => parts[i].id,
        getPartOpacity: (i: number) => parts[i].opacity,
      },
      motionManager: {
        definitions: {
          Idle: [{ File: "idle_01.motion3.json" }],
          TapHead: [{ File: "pat.motion3.json" }],
        },
        expressionManager: {
          definitions: [
            { Name: "f01_blush", File: "expressions/f01_blush.exp3.json" },
            { Name: "happy", File: "expressions/happy.exp3.json" },
          ],
        },
      },
      settings: {
        hitAreas: [{ Name: "Head" }, { Name: "Body" }],
      },
    },
  };
}

describe("live2dCatalog", () => {
  it("categorizes parameters and detects props", () => {
    const cat = extractLive2DCatalog(createFakeModel(), "m1", "Haru");
    const byId = Object.fromEntries(cat.parameters.map((p) => [p.id, p.category]));
    expect(byId.ParamEyeLOpen).toBe("eyes");
    expect(byId.ParamBrowLY).toBe("brows");
    expect(byId.ParamMouthOpenY).toBe("mouth");
    expect(byId.ParamAngleX).toBe("head");
    expect(byId.ParamBodyAngleX).toBe("body");
    expect(byId.ParamArmL).toBe("arms");
    expect(byId.ParamHairFront).toBe("physics");
    expect(byId.ParamGlasses).toBe("prop");

    const propIds = cat.detectedProps.map((p) => p.id);
    expect(propIds).toContain("ParamGlasses");
    expect(propIds).toContain("ParamCustomSwitch");
    expect(propIds).not.toContain("ParamEyeLOpen");
    expect(cat.hitAreas).toEqual(["Head", "Body"]);
    expect(cat.motionGroups).toEqual({ Idle: 1, TapHead: 1 });
  });

  it("normalizes expression stems cleanly", () => {
    expect(normalizeExpressionStem("expressions/f01_blush.exp3.json")).toBe("blush");
    expect(normalizeExpressionStem("C:\\models\\f02_happy_smile.exp3.json")).toBe("happy smile");
  });

  it("builds a compact prompt summary without raw physics params", () => {
    const cat = extractLive2DCatalog(createFakeModel(), "m1", "Haru");
    const summary = compactCatalogForPrompt(cat);
    expect(summary).toContain("Live2D model: Haru");
    expect(summary).toContain("Expressions: f01_blush, happy");
    expect(summary).toContain("Props/toggles:");
    expect(summary).not.toContain("ParamHairFront");
  });

  it("computes distinct collision-free studioIds for same-named model files", () => {
    const a = computeLive2DStudioId("models/live2d/folderA/model.model3.json");
    const b = computeLive2DStudioId("models/live2d/folderB/model.model3.json");
    expect(a).toBe("folderA_model");
    expect(b).toBe("folderB_model");
    expect(a).not.toBe(b);

    const cn = computeLive2DStudioId("models/live2d/雪熊企划_八千代辉夜姬/kaguya.model3.json");
    const jp = computeLive2DStudioId("models/live2d/初音ミク_v2/miku.model3.json");
    expect(cn).not.toBe(jp);
    expect(cn).toMatch(/_[0-9a-f]{8}$/);
    expect(jp).toMatch(/_[0-9a-f]{8}$/);
    expect(cn).toBe(computeLive2DStudioId("models/live2d/雪熊企划_八千代辉夜姬/kaguya.model3.json"));
    expect(computeLive2DStudioId("blob:http://tauri.localhost/1234-5678", "haru")).toBe("haru");
  });
});
