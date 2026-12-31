// Тонкий місток до Assimp: обходить сцену й віддає кожну сітку одним викликом.
#include <assimp/DefaultIOSystem.h>
#include <assimp/Importer.hpp>
#include <assimp/config.h>
#include <assimp/material.h>
#include <assimp/postprocess.h>
#include <assimp/scene.h>
#include <climits>
#include <cstdint>
#include <cstring>
#include <exception>
#include <functional>
#include <string>
#include <vector>

/// Прибирає зі сцени все, що показує повз межі: зіпсований файл інакше закрив би програму під час обробки.
/// Кістки й морфи не показуємо, тож вони лише займали б пам'ять.
static void clean(aiScene* s) {
    for (unsigned i = 0; i < s->mNumMeshes; i++) {
        aiMesh* a = s->mMeshes[i];
        if (!a) continue;
        if (a->mBones) { for (unsigned b = 0; b < a->mNumBones; b++) delete a->mBones[b]; delete[] a->mBones; }
        a->mBones = nullptr; a->mNumBones = 0;
        if (a->mAnimMeshes) { for (unsigned b = 0; b < a->mNumAnimMeshes; b++) delete a->mAnimMeshes[b]; delete[] a->mAnimMeshes; }
        a->mAnimMeshes = nullptr; a->mNumAnimMeshes = 0;
        const unsigned nv = a->mVertices ? a->mNumVertices : 0;
        unsigned keep = 0;
        for (unsigned f = 0; f < a->mNumFaces && a->mFaces; f++) {
            aiFace& x = a->mFaces[f];
            bool ok = x.mNumIndices > 0 && x.mIndices;
            for (unsigned k = 0; ok && k < x.mNumIndices; k++) ok = x.mIndices[k] < nv;
            if (!ok) continue;
            std::swap(a->mFaces[keep].mNumIndices, x.mNumIndices);
            std::swap(a->mFaces[keep].mIndices, x.mIndices);
            keep++;
        }
        a->mNumFaces = keep;
    }
    // Порожні сітки обробка не чекає, тож лишаємо тільки справжні й переписуємо номери у вузлах.
    std::vector<unsigned> to(s->mNumMeshes, UINT_MAX);
    unsigned n = 0;
    for (unsigned i = 0; i < s->mNumMeshes; i++) {
        aiMesh* a = s->mMeshes[i];
        s->mMeshes[i] = nullptr;
        if (!a || !a->mNumFaces) { delete a; continue; }
        to[i] = n;
        s->mMeshes[n++] = a;
    }
    s->mNumMeshes = n;
    std::vector<aiNode*> stack{s->mRootNode};
    while (!stack.empty()) {
        aiNode* d = stack.back();
        stack.pop_back();
        unsigned k = 0;
        for (unsigned i = 0; i < d->mNumMeshes && d->mMeshes; i++) if (d->mMeshes[i] < to.size() && to[d->mMeshes[i]] != UINT_MAX) d->mMeshes[k++] = to[d->mMeshes[i]];
        d->mNumMeshes = k;
        k = 0;
        for (unsigned i = 0; i < d->mNumChildren && d->mChildren; i++) if (d->mChildren[i]) { d->mChildren[k++] = d->mChildren[i]; stack.push_back(d->mChildren[i]); }
        d->mNumChildren = k;
    }
}

extern "C" typedef int (*shybka_ok)(void* ctx, const char* path);
/// Файли, на які посилається модель, спершу перевіряє програма: чужих комп'ютерів і пристроїв не чіпаємо.
class Guard : public Assimp::IOSystem {
    Assimp::DefaultIOSystem disk; void* ctx; shybka_ok ok;
public:
    Guard(void* c, shybka_ok f) : ctx(c), ok(f) {}
    bool Exists(const char* p) const override { return p && ok(ctx, p) && disk.Exists(p); }
    char getOsSeparator() const override { return disk.getOsSeparator(); }
    Assimp::IOStream* Open(const char* p, const char* mode = "rb") override { return p && ok(ctx, p) ? disk.Open(p, mode) : nullptr; }
    void Close(Assimp::IOStream* f) override { disk.Close(f); }
    bool ComparePaths(const char* a, const char* b) const override { return disk.ComparePaths(a, b); }
};

extern "C" {
typedef void (*shybka_mesh)(void* ctx, const char* name, const float* m, const float* pos, size_t nv,
                         const uint32_t* idx, size_t ni, const float* rgb, const float* vcol, const float* uv, int tex);
typedef void (*shybka_tex)(void* ctx, int id, const char* path, const uint8_t* data, size_t len, unsigned w, unsigned h);

int shybka_import(const char* path, const uint8_t* data, size_t len, const char* hint, void* ctx, shybka_mesh cb, shybka_tex tcb, shybka_ok ok, size_t limit,
               double* unit, char* err, size_t cap) {
    auto fail = [&](const char* s) { std::strncpy(err, s ? s : "", cap - 1); err[cap - 1] = 0; return 0; };
    try {
        Assimp::Importer imp;
        imp.SetIOHandler(new Guard(ctx, ok));
        imp.SetPropertyInteger(AI_CONFIG_PP_SBP_REMOVE, aiPrimitiveType_POINT | aiPrimitiveType_LINE);
        imp.SetPropertyBool(AI_CONFIG_IMPORT_FBX_PRESERVE_PIVOTS, false);
        imp.SetPropertyBool(AI_CONFIG_IMPORT_NO_SKELETON_MESHES, true);
        const unsigned flags = aiProcess_Triangulate | aiProcess_SortByPType;
        const aiScene* s = path ? imp.ReadFile(path, 0) : imp.ReadFileFromMemory(data, len, 0, hint);
        if (!s || !s->mRootNode) return fail(imp.GetErrorString());
        clean(const_cast<aiScene*>(s));
        // Нічого не лишилося: відповідь про порожній файл дасть сама програма.
        if (!s->mNumMeshes) return 1;
        s = imp.ApplyPostProcessing(flags);
        if (!s || !s->mRootNode) return fail(imp.GetErrorString());
        if (s->mMetaData) {
            float f; double d;
            if (s->mMetaData->Get("UnitScaleFactor", f)) *unit = f;
            else if (s->mMetaData->Get("UnitScaleFactor", d)) *unit = d;
        }
        std::vector<int> texOf(s->mNumMaterials, -1);
        std::vector<float> rgba, uv;
        std::vector<uint32_t> idx;
        for (unsigned i = 0; i < s->mNumMaterials; i++) {
            aiString f;
            const aiMaterial* mt = s->mMaterials[i];
            if (mt->GetTexture(aiTextureType_BASE_COLOR, 0, &f) != AI_SUCCESS && mt->GetTexture(aiTextureType_DIFFUSE, 0, &f) != AI_SUCCESS) continue;
            texOf[i] = int(i);
            // Вбудована картинка: стиснена (mHeight == 0) або готові пікселі BGRA.
            if (const aiTexture* t = s->GetEmbeddedTexture(f.C_Str()))
                tcb(ctx, int(i), "", reinterpret_cast<const uint8_t*>(t->pcData), t->mHeight ? size_t(t->mWidth) * t->mHeight * 4 : t->mWidth, t->mHeight ? t->mWidth : 0, t->mHeight);
            else tcb(ctx, int(i), f.C_Str(), nullptr, 0, 0, 0);
        }
        size_t total = 0;
        std::function<void(const aiNode*, aiMatrix4x4, int)> walk = [&](const aiNode* n, aiMatrix4x4 m, int depth) {
            if (depth > 256 || total > limit) return;
            m = m * n->mTransformation;
            for (unsigned i = 0; i < n->mNumMeshes; i++) {
                const aiMesh* a = s->mMeshes[n->mMeshes[i]];
                idx.clear();
                for (unsigned f = 0; f < a->mNumFaces; f++)
                    if (a->mFaces[f].mNumIndices == 3) idx.insert(idx.end(), a->mFaces[f].mIndices, a->mFaces[f].mIndices + 3);
                if (idx.empty() || !a->mVertices) continue;
                total += idx.size() / 3;
                rgba.clear();
                if (a->mColors[0]) for (unsigned v = 0; v < a->mNumVertices; v++) {
                    const aiColor4D& c = a->mColors[0][v];
                    rgba.insert(rgba.end(), {c.r, c.g, c.b, c.a});
                }
                float rgb[3]; const float* pc = nullptr;
                if (a->mMaterialIndex < s->mNumMaterials) {
                    const aiMaterial* mt = s->mMaterials[a->mMaterialIndex];
                    aiColor4D c; aiString nm; mt->Get(AI_MATKEY_NAME, nm);
                    // Матеріал-заглушка Assimp кольору не задає.
                    if (std::strcmp(nm.C_Str(), AI_DEFAULT_MATERIAL_NAME) &&
                        (mt->Get(AI_MATKEY_BASE_COLOR, c) == AI_SUCCESS || mt->Get(AI_MATKEY_COLOR_DIFFUSE, c) == AI_SUCCESS)) {
                        rgb[0] = c.r; rgb[1] = c.g; rgb[2] = c.b; pc = rgb;
                    }
                }
                uv.clear();
                int tex = a->mMaterialIndex < s->mNumMaterials ? texOf[a->mMaterialIndex] : -1;
                if (tex >= 0 && a->mTextureCoords[0]) for (unsigned v = 0; v < a->mNumVertices; v++) { uv.push_back(a->mTextureCoords[0][v].x); uv.push_back(1.f - a->mTextureCoords[0][v].y); }
                const char* nm = n->mName.length ? n->mName.C_Str() : a->mName.C_Str();
                float mm[16] = {m.a1, m.b1, m.c1, m.d1, m.a2, m.b2, m.c2, m.d2, m.a3, m.b3, m.c3, m.d3, m.a4, m.b4, m.c4, m.d4};
                cb(ctx, nm, mm, &a->mVertices[0].x, a->mNumVertices, idx.data(), idx.size(), pc, rgba.empty() ? nullptr : rgba.data(), uv.empty() ? nullptr : uv.data(), tex);
            }
            for (unsigned i = 0; i < n->mNumChildren; i++) walk(n->mChildren[i], m, depth + 1);
        };
        walk(s->mRootNode, aiMatrix4x4(), 0);
        return 1;
    } catch (const std::exception& e) { return fail(e.what()); } catch (...) { return fail("unknown"); }
}
}
