// The cat's head, drawn natively from the same shapes and colours as src/Cat.tsx, so the cat
// in the island is the cat on the desktop. Coordinates are the SVG's 180 × 180 space.
import SwiftUI
import SurfaceKit

/// How the face looks this frame.
struct FacePose {
    /// Where the cat looks, −1…1 on each axis.
    var gaze = CGPoint.zero
    /// 0 open … 1 shut.
    var lid: Double = 0
    var eyes: Eyes = .open
    var mouth: Mouth = .rest
    /// Pupils grow when something has the cat's attention.
    var pupil: Double = 1
    /// Head tilt, degrees.
    var tilt: Double = 0
    /// Ear flick, degrees, for the right ear.
    var ear: Double = 0

    enum Eyes { case open, happy, closed, squeeze, wink }
    enum Mouth { case rest, smile, frown, speaking, yawn }
}

struct CatFace {
    let look: SurfaceKit.Cat

    /// The bandana hangs below the chin, down to y = 148 in the 180 × 180 drawing.
    var bounds: CGRect {
        let bandana = look.character == "cat" && look.accessory == "bandana"
        return CGRect(x: 35, y: 30, width: 110, height: bandana ? 122 : 112)
    }

    func draw(_ context: inout GraphicsContext, pose: FacePose) {
        if look.character == "orb" {
            drawOrb(&context, pose: pose)
            return
        }
        let coat = Coat.named(look.coat)
        let accent = RGB(hex: look.accent)
        let tabby = look.coat == "ginger" || look.coat == "gray"
        let deep = look.coat == "white" ? RGB(hex: "#B6ADB8") : coat.shade.mix(coat.outline, 0.44)
        let tuft = coat.belly.mix(white, 0.5)
        let leftEar = coat.point ?? coat.patchA ?? coat.base
        let rightEar = coat.point ?? coat.patchB ?? coat.base
        let dark = coat.base.luminance < 0.12
        let lids = dark ? RGB(hex: "#F4E9DA") : look.coat == "siamese" ? RGB(hex: "#2E1F18") : coat.outline.mix(ink, 0.32)
        let mouthLine: RGB
        switch look.coat {
        case "siamese": mouthLine = RGB(hex: "#F9CEAD")
        case "black": mouthLine = RGB(hex: "#F5DCD1")
        default: mouthLine = coat.outline.mix(ink, 0.4)
        }
        let rim = dark ? coat.base.mix("#E5DBFF", 0.4) : coat.outline.mix(coat.base, 0.18)
        let contour = dark ? coat.base.mix("#B9B1CD", 0.21) : coat.outline.mix(ink, 0.21)
        let edge = GraphicsContext.Shading.linearGradient(
            Gradient(stops: [.init(color: rim.color, location: 0), .init(color: contour.color, location: 0.72)]),
            startPoint: CGPoint(x: 62, y: 52), endPoint: CGPoint(x: 124, y: 160))
        let line = StrokeStyle(lineWidth: 1.95, lineCap: .round, lineJoin: .round)
        let headFill = GraphicsContext.Shading.radialGradient(
            Gradient(colors: [coat.base.mix(white, dark ? 0.15 : 0.3).color, coat.base.color]),
            center: CGPoint(x: 76, y: 70), startRadius: 0, endRadius: 48)

        var head = context
        // The head turns toward the cursor, as `.cat-head-gaze` does in styles.css.
        head.translateBy(x: pose.gaze.x * 1.6, y: pose.gaze.y * 1.1)
        head.rotate(around: CGPoint(x: 90, y: 96), by: .degrees(pose.gaze.x * 2.5 + pose.tilt))

        // Ears, behind the head.
        drawEar(&head, fill: leftEar, coat: coat, tuft: tuft, edge: edge, line: line, flick: 0)
        var mirrored = head
        mirrored.translateBy(x: 180, y: 0)
        mirrored.scaleBy(x: -1, y: 1)
        drawEar(&mirrored, fill: rightEar, coat: coat, tuft: tuft, edge: edge, line: line, flick: pose.ear)

        let headPath = SVGPath.path("M49 93C49 74 61 60 80 56Q87 55 92 50Q93 53 91 55Q96 54 100 52L98 56C117 58 131 73 131 93Q131 97 135 100L131 101Q132 105 135 107L128 108C122 121 107 127 90 127C73 127 58 121 52 108L45 107Q48 105 49 101L45 100Q49 97 49 93Z")
        head.fill(headPath, with: headFill)
        if look.coat == "calico", let a = coat.patchA, let b = coat.patchB {
            head.fill(SVGPath.path("M49 96C48 76 61 60 81 56C87 65 84 77 76 81C65 81 64 95 49 96Z"), with: .color(a.color))
            head.fill(SVGPath.path("M100 56C118 59 132 73 131 94C117 95 117 83 106 80Q94 73 100 56Z"), with: .color(b.color))
        }
        if tabby, let marks = coat.marks {
            head.fill(SVGPath.path("M77 57Q77 67 85 74L82 56ZM87 56Q88 70 90 77Q93 68 93 56ZM98 56L95 74Q102 68 103 57ZM50 87Q57 89 61 96Q55 95 49 92ZM49 97Q56 97 61 102Q55 102 48 100ZM130 87Q123 89 119 96Q125 95 131 92ZM131 97Q124 97 119 102Q125 102 132 100Z"), with: .color(marks.color))
        }
        head.fill(headPath, with: .radialGradient(
            Gradient(stops: [.init(color: deep.opacity(0), location: 0.47),
                             .init(color: deep.opacity(0.57), location: 0.9),
                             .init(color: deep.opacity(0.37), location: 1)]),
            center: CGPoint(x: 83, y: 80), startRadius: 0, endRadius: 50))
        head.stroke(headPath, with: edge, style: line)
        head.stroke(SVGPath.path("M52 88Q54 71 70 63M110 63Q124 71 127 83"),
                    with: .color(RGB(hex: "#FFF7E9").opacity(dark ? 0.24 : 0.34)), style: StrokeStyle(lineWidth: 1.65, lineCap: .round))

        // Muzzle, or the tuxedo's blaze, or the Siamese mask.
        switch look.coat {
        case "tuxedo":
            head.fill(SVGPath.path("M68 111C69 105 76 105 81 101C88 96 85 86 90 78C96 87 92 96 99 101C104 105 111 105 112 111C112 119 100 125 90 125C80 125 68 119 68 111Z"), with: .color(coat.belly.color))
        case "siamese":
            let point = coat.point ?? coat.outline
            ellipse(&head, center: CGPoint(x: 90, y: 102), rx: 36, ry: 24, stops: [(point, 0.95, 0), (point, 0.82, 0.4), (point, 0.38, 0.75), (point, 0, 1)])
        default:
            head.fill(SVGPath.path("M70 111C70 104 79 100 84 100Q90 94 96 100C101 100 110 104 110 111C110 120 100 124 90 124C80 124 70 120 70 111Z"), with: .radialGradient(
                Gradient(stops: [.init(color: coat.belly.color, location: 0), .init(color: coat.belly.color, location: 0.74), .init(color: coat.belly.opacity(0), location: 1)]),
                center: CGPoint(x: 90, y: 110), startRadius: 0, endRadius: 21))
        }

        // Blush.
        let blush = RGB(hex: "#FF8DA1")
        for x in [63.0, 117.0] {
            ellipse(&head, center: CGPoint(x: x, y: 108), rx: 7.5, ry: 4.4, stops: [(blush, min(1, coat.blush * 1.6), 0), (blush, 0, 1)])
        }

        // Eyes.
        head.fill(SVGPath.path("M67 79Q71 74 76 78Q72 77 67 79ZM113 79Q109 74 104 78Q108 77 113 79Z"), with: .color((dark ? tuft : contour).opacity(0.64)))
        switch pose.eyes {
        case .open, .wink:
            drawEye(&head, cx: 73, iris: look.eyes == "odd" ? Coat.eye("blue") : Coat.eye(look.eyes), pose: pose, headFill: headFill)
            if pose.eyes == .open {
                drawEye(&head, cx: 107, iris: look.eyes == "odd" ? Coat.eye("amber") : Coat.eye(look.eyes), pose: pose, headFill: headFill)
            } else {
                head.stroke(SVGPath.path("M97 95Q106 100.5 115 95"), with: .color(lids.color), style: StrokeStyle(lineWidth: 2.6, lineCap: .round))
            }
        case .happy:
            head.stroke(SVGPath.path("M66 97Q74 88 82 97M98 97Q106 88 114 97"), with: .color(lids.color), style: StrokeStyle(lineWidth: 2.4, lineCap: .round))
        case .closed:
            head.stroke(SVGPath.path("M65 95Q74 101 83 95M97 95Q106 101 115 95"), with: .color(lids.color), style: StrokeStyle(lineWidth: 2.4, lineCap: .round))
        case .squeeze:
            head.stroke(SVGPath.path("M67.5 89.5L79 94.5L67.5 99.5M112.5 89.5L101 94.5L112.5 99.5"), with: .color(lids.color), style: StrokeStyle(lineWidth: 2.6, lineCap: .round, lineJoin: .round))
        }

        // Nose.
        head.fill(SVGPath.path("M86 106C86 104.1 94 104.1 94 106C94 107.5 91.4 110 90 110C88.6 110 86 107.5 86 106Z"), with: .linearGradient(
            Gradient(colors: [coat.nose.mix(white, 0.13).color, coat.nose.mix("#94374D", 0.5).color]), startPoint: CGPoint(x: 90, y: 104.8), endPoint: CGPoint(x: 90, y: 110)))
        head.fill(Path(ellipseIn: CGRect(x: 88.6 - 1.3, y: 106.2 - 0.75, width: 2.6, height: 1.5)), with: .color(white.opacity(0.55)))

        // Mouth.
        let mouthStyle = StrokeStyle(lineWidth: 1.6, lineCap: .round, lineJoin: .round)
        let inside = RGB(hex: "#7A3B4A")
        switch pose.mouth {
        case .rest:
            head.stroke(SVGPath.path("M90 109.7V112.3M83 113C84.4 115.6 88.2 115.8 90 112.3C91.8 115.8 95.6 115.6 97 113"), with: .color(mouthLine.color), style: mouthStyle)
        case .smile:
            let smile = SVGPath.path("M83.5 112C85 119.5 95 119.5 96.5 112C93 113.6 87 113.6 83.5 112Z")
            head.fill(smile, with: .color(inside.color))
            head.stroke(smile, with: .color(mouthLine.color), style: StrokeStyle(lineWidth: 1.4, lineJoin: .round))
        case .frown:
            head.stroke(SVGPath.path("M85 116Q90 112 95 116"), with: .color(mouthLine.color), style: StrokeStyle(lineWidth: 1.7, lineCap: .round))
        case .speaking:
            head.fill(SVGPath.path("M86 113C88 112 92 112 94 113C94 118 92 120 90 120C88 120 86 118 86 113Z"), with: .color(inside.color))
        case .yawn:
            head.fill(Path(ellipseIn: CGRect(x: 90 - 5.2, y: 117 - 6.8, width: 10.4, height: 13.6)), with: .color(inside.color))
            head.fill(Path(ellipseIn: CGRect(x: 90 - 3.2, y: 120.6 - 2.4, width: 6.4, height: 4.8)), with: .color(RGB(hex: "#F08A98").color))
        }

        // Whiskers.
        head.stroke(SVGPath.path("M74 109h.1M78 111h.1M74 114h.1M106 109h-.1M102 111h-.1M106 114h-.1"), with: .color(coat.whisker.opacity(0.5)), style: StrokeStyle(lineWidth: 1.5, lineCap: .round))
        head.stroke(SVGPath.path("M67 109Q52 104 37 106M68 113Q54 110 45 113M69 116Q57 118 50 124M113 109Q128 104 143 106M112 113Q126 110 135 113M111 116Q123 118 130 124"), with: .color(coat.whisker.opacity(0.86)), style: StrokeStyle(lineWidth: 1.15, lineCap: .round))

        drawAccessory(&head, accent: accent, coat: coat)
        if let outfit = look.outfit { drawOutfit(&head, outfit) }
    }

    private func drawEar(_ context: inout GraphicsContext, fill: RGB, coat: Coat, tuft: RGB, edge: GraphicsContext.Shading, line: StrokeStyle, flick: Double) {
        var ear = context
        if flick != 0 { ear.rotate(around: CGPoint(x: 70, y: 70), by: .degrees(flick)) }
        let outer = SVGPath.path("M52 82C46 71 44 49 49 39C53 31 72 47 82 59L74 81Z")
        ear.fill(outer, with: .color(fill.color))
        ear.stroke(outer, with: edge, style: line)
        ear.fill(outer, with: .linearGradient(
            Gradient(stops: [.init(color: white.opacity(0.3), location: 0),
                             .init(color: coat.outline.opacity(0), location: 0.4),
                             .init(color: coat.outline.opacity(0.32), location: 1)]),
            startPoint: CGPoint(x: 54, y: 38), endPoint: CGPoint(x: 64, y: 74)))
        ear.fill(SVGPath.path("M54 73C50 63 50 51 52 43C59 44 69 54 74 62Z"), with: .linearGradient(
            Gradient(colors: [coat.ear.mix("#A0444E", 0.45).color, coat.ear.color]),
            startPoint: CGPoint(x: 0, y: 43), endPoint: CGPoint(x: 0, y: 69)))
        ear.fill(SVGPath.path("M53 44Q61 48 66 56Q59 50 53 50Q52 57 53 62Q51 54 53 44Z"), with: .color(coat.outline.opacity(0.26)))
        ear.fill(SVGPath.path("M55 73Q57 68 53 61Q57 62 60 66Q59 60 56 56Q64 58 67 65L61 73Z"), with: .color(tuft.opacity(0.9)))
    }

    private func drawEye(_ context: inout GraphicsContext, cx: CGFloat, iris: RGB, pose: FacePose, headFill: GraphicsContext.Shading) {
        let eye = Path(ellipseIn: CGRect(x: cx - 9.6, y: 83.7, width: 19.2, height: 20.6))
        context.fill(eye, with: .radialGradient(
            Gradient(stops: [.init(color: iris.mix("#FFF4C7", 0.48).color, location: 0),
                             .init(color: iris.color, location: 0.38),
                             .init(color: iris.mix(ink, 0.55).color, location: 0.76),
                             .init(color: ink.color, location: 1)]),
            center: CGPoint(x: cx, y: 101.2), startRadius: 0, endRadius: 15))
        var inner = context
        inner.clip(to: eye)
        var look = inner
        look.translateBy(x: pose.gaze.x * 2.3 + cx, y: pose.gaze.y * 2.1 + 93.1)
        look.scaleBy(x: pose.pupil, y: pose.pupil)
        look.fill(Path(ellipseIn: CGRect(x: -6.1, y: -7.65, width: 12.2, height: 15.3)), with: .linearGradient(
            Gradient(colors: [RGB(hex: "#382C41").color, RGB(hex: "#1B1523").color, RGB(hex: "#362739").color]),
            startPoint: CGPoint(x: 0, y: -7.65), endPoint: CGPoint(x: 0, y: 7.65)))

        // The light stays fixed as the pupil follows the pointer.
        inner.fill(SVGPath.path("M\(cx - 10) 93Q\(cx) 86 \(cx + 10) 93V82H\(cx - 10)Z"), with: .color(RGB(hex: "#170F25").opacity(0.28)))
        inner.fill(Path(ellipseIn: CGRect(x: cx - 6.05, y: 86.7, width: 5.3, height: 5.4)), with: .color(.white))
        inner.fill(Path(ellipseIn: CGRect(x: cx + 2.85, y: 87.65, width: 3.7, height: 1.9)), with: .color(white.opacity(0.23)))
        inner.fill(Path(ellipseIn: CGRect(x: cx + 2.45, y: 97.15, width: 2.7, height: 2.7)), with: .color(RGB(hex: "#FFF8DD").color))
        inner.stroke(SVGPath.path("M\(cx - 5.7) 100Q\(cx - 2.4) 103.3 \(cx + 2) 102"),
                     with: .color(RGB(hex: "#FFF3D1").opacity(0.65)), style: StrokeStyle(lineWidth: 1.3, lineCap: .round))
        if pose.lid > 0.01 {
            // The upper lid slides down over the eye, as `.cat-lid` does.
            var lid = inner
            lid.translateBy(x: 0, y: -24 + 30 * min(1, pose.lid))
            lid.fill(SVGPath.path("M\(cx - 11) 70H\(cx + 11)V92Q\(cx) 99 \(cx - 11) 92Z"), with: headFill)
            lid.stroke(SVGPath.path("M\(cx + 11) 92Q\(cx) 99 \(cx - 11) 92"), with: .color(ink.color), style: StrokeStyle(lineWidth: 2.2, lineCap: .round))
        }
        context.stroke(eye, with: .color(ink.color), style: StrokeStyle(lineWidth: 1.35))
        context.stroke(SVGPath.path("M\(cx - 9.4) 92C\(cx - 8) 81 \(cx + 7.5) 80 \(cx + 9.4) 92"),
                       with: .color(ink.color), style: StrokeStyle(lineWidth: 2.25, lineCap: .round))
    }

    private func drawAccessory(_ context: inout GraphicsContext, accent: RGB, coat: Coat) {
        switch look.accessory {
        case "bow":
            var bow = context
            bow.translateBy(x: 117, y: 58)
            bow.rotate(by: .degrees(18))
            bow.scaleBy(x: 1.25, y: 1.25)
            bow.translateBy(x: -117, y: -58)
            let outline = StrokeStyle(lineWidth: 1.1, lineJoin: .round)
            for wing in ["M117 58C111 51 105 53 106 59C107 65 113 63 117 58Z", "M117 58C123 51 129 53 128 59C127 65 121 63 117 58Z"] {
                bow.fill(SVGPath.path(wing), with: .color(accent.color))
                bow.stroke(SVGPath.path(wing), with: .color(.black.opacity(0.2)), style: outline)
            }
            bow.stroke(SVGPath.path("M113.5 56.4C111 54.6 108.6 55 108.2 57.4M120.5 56.4C123 54.6 125.4 55 125.8 57.4"), with: .color(.white.opacity(0.4)), style: StrokeStyle(lineWidth: 1, lineCap: .round))
            bow.stroke(SVGPath.path("M115 60L112 68M119 60L122 68"), with: .color(accent.color), style: StrokeStyle(lineWidth: 2.4, lineCap: .round))
            bow.fill(Path(ellipseIn: CGRect(x: 117 - 3.2, y: 58 - 3.2, width: 6.4, height: 6.4)), with: .color(accent.mix("#1D1720", 0.12).color))
        case "hat":
            var hat = context
            hat.translateBy(x: 90, y: 61)
            hat.rotate(by: .degrees(-10))
            hat.scaleBy(x: 1.35, y: 1.35)
            hat.translateBy(x: -90, y: -61)
            let felt = RGB(hex: "#3A3245").color
            hat.fill(SVGPath.path("M80 60V44C80 42.5 81.5 41 83 41H97C98.5 41 100 42.5 100 44V60Z"), with: .color(felt))
            hat.fill(Path(CGRect(x: 80, y: 53, width: 20, height: 4)), with: .color(accent.color))
            hat.fill(Path(ellipseIn: CGRect(x: 74, y: 56.9, width: 32, height: 7.2)), with: .color(felt))
            hat.stroke(SVGPath.path("M83.5 45V51"), with: .color(.white.opacity(0.25)), style: StrokeStyle(lineWidth: 1.6, lineCap: .round))
        case "flowers":
            context.stroke(SVGPath.path("M71 65L73 63M83 59L85 59M96 59L98 59M108 63L110 65"), with: .color(RGB(hex: "#7FB069").color), style: StrokeStyle(lineWidth: 3, lineCap: .round))
            let petals = [accent, RGB(hex: "#FF9FB5"), white]
            for (index, center) in [(66.0, 69.0), (77.0, 62.0), (90.0, 59.0), (103.0, 62.0), (114.0, 69.0)].enumerated() {
                for angle in stride(from: 0.0, to: 360.0, by: 72.0) {
                    let x = center.0 + 2.9 * cos(angle * .pi / 180), y = center.1 + 2.9 * sin(angle * .pi / 180)
                    context.fill(Path(ellipseIn: CGRect(x: x - 2.6, y: y - 2.6, width: 5.2, height: 5.2)), with: .color(petals[index % 3].color))
                }
                context.fill(Path(ellipseIn: CGRect(x: center.0 - 1.8, y: center.1 - 1.8, width: 3.6, height: 3.6)), with: .color(RGB(hex: "#FFD45C").color))
            }
        case "bell":
            let band = SVGPath.path("M67 121Q90 133 113 121")
            context.stroke(band, with: .color(coat.outline.opacity(0.7)), style: StrokeStyle(lineWidth: 7, lineCap: .round))
            context.stroke(band, with: .color(accent.color), style: StrokeStyle(lineWidth: 4.6, lineCap: .round))
            context.stroke(SVGPath.path("M70 120.6Q90 130.6 110 120.6"), with: .color(.white.opacity(0.3)), style: StrokeStyle(lineWidth: 1.2, lineCap: .round))
            let bell = Path(ellipseIn: CGRect(x: 85, y: 125.5, width: 10, height: 10))
            context.fill(bell, with: .radialGradient(Gradient(stops: [.init(color: RGB(hex: "#FFF1B0").color, location: 0), .init(color: RGB(hex: "#F6C945").color, location: 0.45), .init(color: RGB(hex: "#C9921F").color, location: 1)]), center: CGPoint(x: 88.6, y: 128.5), startRadius: 0, endRadius: 7.5))
            context.stroke(bell, with: .color(RGB(hex: "#B5891F").color), style: StrokeStyle(lineWidth: 1.2))
            context.stroke(SVGPath.path("M87 130Q90 131 93 130M90 133V135"), with: .color(RGB(hex: "#8A6614").color), style: StrokeStyle(lineWidth: 1, lineCap: .round))
            context.fill(Path(ellipseIn: CGRect(x: 88.8, y: 131.4, width: 2.4, height: 2.4)), with: .color(RGB(hex: "#8A5614").color))
            context.fill(Path(ellipseIn: CGRect(x: 87.2, y: 127.6, width: 2.4, height: 2.4)), with: .color(white.opacity(0.8)))
        case "bandana":
            let cloth = GraphicsContext.Shading.linearGradient(
                Gradient(colors: [accent.mix(ink, 0.27).color, accent.color, accent.mix("#932C31", 0.28).color]),
                startPoint: CGPoint(x: 66, y: 121), endPoint: CGPoint(x: 104, y: 148))
            for shape in ["M107 125Q117 119 124 122Q119 131 111 130Q119 131 119 139Q109 138 106 129Z", "M66 121Q90 131 114 121L109 129Q102 141 92 147Q90 148 88 147Q78 142 71 129Z"] {
                let panel = SVGPath.path(shape)
                context.fill(panel, with: cloth)
                context.stroke(panel, with: .color(accent.mix(ink, 0.44).color), style: StrokeStyle(lineWidth: 1.4, lineJoin: .round))
            }
            context.fill(SVGPath.path("M68 122Q90 131 112 122L110 127Q90 135 70 127Z"), with: .color(accent.mix(ink, 0.17).color))
            context.stroke(SVGPath.path("M72 127Q90 134 108 127"), with: .color(RGB(hex: "#FFF3D6").opacity(0.63)), style: StrokeStyle(lineWidth: 1.3, lineCap: .round))
            let thread = RGB(hex: "#FFF7D9")
            context.stroke(SVGPath.path("M78 133Q84 141 90 144Q96 141 102 133"), with: .color(thread.opacity(0.85)), style: StrokeStyle(lineWidth: 1.1, lineCap: .round, dash: [2, 3]))
            context.fill(SVGPath.path("M90 131.4Q90 136 94.6 136Q90 136 90 140.6Q90 136 85.4 136Q90 136 90 131.4Z"), with: .color(thread.color))
        default:
            break
        }
    }

    /// The orb character, from src/Pet.tsx.
    private func drawOrb(_ context: inout GraphicsContext, pose: FacePose) {
        let ring = Path(ellipseIn: CGRect(x: 90 - 67, y: 93 - 21, width: 134, height: 42))
            .applying(CGAffineTransform(translationX: 90, y: 93).rotated(by: -28 * .pi / 180).translatedBy(x: -90, y: -93))
        context.stroke(ring, with: .color(RGB(hex: "#B98A5E").color), style: StrokeStyle(lineWidth: 2))
        let ball = Path(ellipseIn: CGRect(x: 37, y: 40, width: 106, height: 106))
        context.fill(ball, with: .radialGradient(Gradient(stops: [.init(color: RGB(hex: "#FFF4D5").color, location: 0), .init(color: RGB(hex: "#E6AF6D").color, location: 0.45), .init(color: RGB(hex: "#8D573B").color, location: 1)]), center: CGPoint(x: 37 + 106 * 0.35, y: 40 + 106 * 0.25), startRadius: 0, endRadius: 106 * 0.8))
        context.stroke(ball, with: .color(RGB(hex: "#F6D2A2").color), style: StrokeStyle(lineWidth: 1.5))
        context.stroke(SVGPath.path("M56 70C61 58 74 51 88 52"), with: .color(RGB(hex: "#FFF8E2").opacity(0.65)), style: StrokeStyle(lineWidth: 5, lineCap: .round))
        var face = context
        face.translateBy(x: pose.gaze.x * 2.3, y: pose.gaze.y * 2.1)
        let eye = RGB(hex: "#563A2F")
        let open = max(0.12, 1 - pose.lid)
        for x in [71.0, 103.0] {
            face.fill(Path(roundedRect: CGRect(x: x, y: 92 - 6 * open, width: 6, height: 12 * open), cornerRadius: 3), with: .color(eye.color))
        }
        let mouth = pose.mouth == .speaking ? Path(ellipseIn: CGRect(x: 86, y: 106, width: 8, height: 10)) : SVGPath.path("M84 109Q90 114 96 109")
        if pose.mouth == .speaking { face.fill(mouth, with: .color(eye.color)) } else { face.stroke(mouth, with: .color(eye.color), style: StrokeStyle(lineWidth: 2.5, lineCap: .round)) }
        var front = context
        front.clip(to: Path(CGRect(x: -110, y: 93, width: 400, height: 200)).applying(CGAffineTransform(translationX: 90, y: 93).rotated(by: -28 * .pi / 180).translatedBy(x: -90, y: -93)))
        front.stroke(ring, with: .color(RGB(hex: "#D4A576").color), style: StrokeStyle(lineWidth: 2))
    }

    /// An ellipse filled with a radial gradient stretched to its shape, as SVG's bounding-box
    /// gradients are. Stops are (colour, opacity, location).
    private func ellipse(_ context: inout GraphicsContext, center: CGPoint, rx: CGFloat, ry: CGFloat, stops: [(RGB, Double, Double)], focusY: CGFloat = 0.5) {
        var layer = context
        layer.translateBy(x: center.x, y: center.y)
        layer.scaleBy(x: 1, y: ry / rx)
        let gradient = Gradient(stops: stops.map { .init(color: $0.0.opacity($0.1), location: $0.2) })
        layer.fill(Path(ellipseIn: CGRect(x: -rx, y: -rx, width: 2 * rx, height: 2 * rx)), with: .radialGradient(gradient, center: CGPoint(x: 0, y: (focusY - 0.5) * 2 * rx), startRadius: 0, endRadius: rx))
    }
}

extension GraphicsContext {
    /// Rotates about a point rather than the origin.
    mutating func rotate(around point: CGPoint, by angle: Angle) {
        translateBy(x: point.x, y: point.y)
        rotate(by: angle)
        translateBy(x: -point.x, y: -point.y)
    }
}
