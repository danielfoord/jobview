// A model to turn and zoom, lit and drawn as in StepView.
import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
import { type Model, type Tree, named } from "./model.ts";

THREE.Object3D.DEFAULT_UP.set(0, 0, 1);
const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(`--${name}`).trim();

/** What isn't one of the asked parts: left out, or there as a ghost. */
type Rest = "hidden" | "ghost";

export class Viewer {
  readonly el = document.createElement("div");
  private renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  private scene = new THREE.Scene();
  private camera = new THREE.PerspectiveCamera(35, 1, 0.1, 1e6);
  private controls = new OrbitControls(this.camera, this.renderer.domElement);
  private light = new THREE.DirectionalLight(0xffffff, 1.6);
  private group = new THREE.Group();
  private box = new THREE.Box3();
  private waiting = false;
  /** Those that turn as this one does. */
  private others: Viewer[] = [];

  constructor() {
    this.el.className = "viewer";
    this.el.append(this.renderer.domElement);
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 1.05;
    this.renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    this.scene.environment = new THREE.PMREMGenerator(this.renderer).fromScene(new RoomEnvironment(), 0.04).texture;
    this.scene.environmentIntensity = 0.55;
    this.scene.add(new THREE.HemisphereLight(0xdfe8ff, 0x30343c, 0.9), this.light, this.light.target, this.group);
    this.controls.zoomToCursor = true;
    this.controls.addEventListener("change", () => {
      this.draw();
      this.others.forEach((o) => o.look(this));
    });
    new ResizeObserver(() => this.resize(this.el.clientWidth, this.el.clientHeight)).observe(this.el);
  }

  /** From now on each of them is turned as the one that the user turns. */
  static together(all: Viewer[]): void {
    for (const v of all) v.others = all.filter((o) => o !== v);
  }

  /** From where another one is seen. Tells nobody, or the two would go on telling each other. */
  private look(from: Viewer): void {
    this.camera.position.copy(from.camera.position);
    this.camera.near = from.camera.near;
    this.camera.far = from.camera.far;
    this.camera.updateProjectionMatrix();
    this.controls.target.copy(from.controls.target);
    this.camera.lookAt(this.controls.target);
    this.draw();
  }

  private resize(width: number, height: number): void {
    if (!width || !height) return;
    this.renderer.setSize(width, height, false);
    this.camera.aspect = width / height;
    this.camera.updateProjectionMatrix();
    this.draw();
  }

  clear(): void {
    this.group.traverse((o) => {
      if (!(o instanceof THREE.Mesh || o instanceof THREE.LineSegments)) return;
      o.geometry.dispose();
      (o.material as THREE.Material).dispose();
    });
    this.group.clear();
    this.draw();
  }

  /** `parts`: which parts of it are meant. None for all. */
  show(model: Model, parts: string[], rest: Rest): void {
    this.clear();
    this.box.makeEmpty();
    const wanted = named(model.tree, parts);
    const shapes = model.shells.map((s) => {
      const solid = new THREE.BufferGeometry();
      solid.setAttribute("position", new THREE.BufferAttribute(s.positions, 3));
      solid.setAttribute("normal", new THREE.BufferAttribute(s.normals, 3));
      if (s.colors) solid.setAttribute("color", new THREE.BufferAttribute(linear(s.colors), 3));
      solid.setIndex(new THREE.BufferAttribute(s.indices, 1));
      solid.computeBoundingBox();
      const edges = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(s.edges, 3));
      return { solid, edges };
    });
    const line = new THREE.LineBasicMaterial({ color: css("edge"), transparent: true, opacity: 0.6 });
    const add = (node: Tree, inside: boolean) => {
      const meant = inside || wanted.has(node);
      for (const i of node.instances) {
        const [shell, shape] = [model.shells[i.shell], shapes[i.shell]];
        if (!shell || !shape || (!meant && rest === "hidden")) continue;
        // Among ghosts, what is meant has the colour of StepView's selection.
        const marked = meant && rest === "ghost" && wanted.size > 0;
        const color = marked ? new THREE.Color(css("select")) : shell.colors ? new THREE.Color(1, 1, 1) : shell.color ? new THREE.Color().setRGB(...shell.color, THREE.SRGBColorSpace) : new THREE.Color(css("part"));
        const ghost = meant ? {} : { transparent: true, opacity: 0.1, depthWrite: false };
        const mesh = new THREE.Mesh(shape.solid, new THREE.MeshStandardMaterial({ color, vertexColors: !!shell.colors && !marked, metalness: 0.05, roughness: 0.6, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1, ...ghost }));
        mesh.matrixAutoUpdate = false;
        mesh.matrix.fromArray(i.matrix);
        if (meant && shell.edges.length) mesh.add(new THREE.LineSegments(shape.edges, line));
        this.box.union(shape.solid.boundingBox!.clone().applyMatrix4(mesh.matrix));
        this.group.add(mesh);
      }
      node.children.forEach((c) => add(c, meant));
    };
    add(model.tree, !wanted.size);
    this.fit();
  }

  /** All of it, from the front, right and above. */
  fit(): void {
    if (this.box.isEmpty()) return;
    const middle = this.box.getCenter(new THREE.Vector3());
    const half = this.box.getSize(new THREE.Vector3()).multiplyScalar(0.5);
    const from = new THREE.Vector3(1, -1, 0.8).normalize();
    const right = new THREE.Vector3(0, 0, 1).cross(from).normalize();
    const up = from.clone().cross(right);
    const tall = Math.tan(THREE.MathUtils.degToRad(this.camera.fov) / 2);
    // As near as can be with every corner of the box in sight.
    let far = 1e-6;
    for (const x of [-1, 1]) for (const y of [-1, 1]) for (const z of [-1, 1]) {
      const corner = new THREE.Vector3(x, y, z).multiply(half);
      far = Math.max(far, corner.dot(from) + 1.08 * Math.max(Math.abs(corner.dot(right)) / (tall * this.camera.aspect), Math.abs(corner.dot(up)) / tall));
    }
    this.camera.near = far / 1000;
    this.camera.far = far * 100;
    this.camera.updateProjectionMatrix();
    this.controls.target.copy(middle);
    this.camera.position.copy(middle).addScaledVector(from, far);
    this.controls.update();
    this.draw();
  }

  /** Draws once before the next frame, however often it is asked. */
  private draw(): void {
    if (this.waiting) return;
    this.waiting = true;
    requestAnimationFrame(() => {
      this.waiting = false;
      this.render();
    });
  }

  private render(): void {
    this.light.position.copy(this.camera.position);
    this.light.target.position.copy(this.controls.target);
    this.renderer.render(this.scene, this.camera);
  }

  /** A small picture, with nothing behind it. */
  picture(model: Model, parts: string[], width: number, height: number): string {
    this.renderer.setPixelRatio(1);
    this.resize(width, height);
    this.show(model, parts, "hidden");
    this.render();
    const url = this.renderer.domElement.toDataURL("image/png");
    this.clear();
    return url;
  }
}

/** Colours as light, which is what shading needs. */
function linear(colors: Uint8Array): Float32Array {
  const table = Float32Array.from({ length: 256 }, (_, v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  return Float32Array.from(colors, (v) => table[v]!);
}
