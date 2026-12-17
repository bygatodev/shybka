// Тонкий місток до Assimp: обходить сцену й віддає кожну сітку одним викликом.
#include <assimp/Importer.hpp>
#include <assimp/config.h>
#include <assimp/material.h>
#include <assimp/postprocess.h>
#include <assimp/scene.h>
#include <cstdint>
#include <cstring>
#include <exception>
#include <functional>
#include <string>
#include <vector>

extern "C" {
typedef void (*shybka_mesh)(void* ctx, const char* name, const float* m, const float* pos, size_t nv,
                         const uint32_t* idx, size_t ni, const float* rgb, const float* vcol, const float* uv, int tex);
typedef void (*shybka_tex)(void* ctx, int id, const char* path, const uint8_t* data, size_t len, unsigned w, unsigned h);

int shybka_import(const char* path, const uint8_t* data, size_t len, const char* hint, void* ctx, shybka_mesh cb, shybka_tex tcb,
               double* unit, char* err, size_t cap) {
    auto fail = [&](const char* s) { std::strncpy(err, s ? s : "", cap - 1); err[cap - 1] = 0; return 0; };
    try {
        Assimp::Importer imp;
        imp.SetPropertyInteger(AI_CONFIG_PP_SBP_REMOVE, aiPrimitiveType_POINT | aiPrimitiveType_LINE);
        imp.SetPropertyBool(AI_CONFIG_IMPORT_FBX_PRESERVE_PIVOTS, false);
        imp.SetPropertyBool(AI_CONFIG_IMPORT_NO_SKELETON_MESHES, true);
        const unsigned flags = aiProcess_Triangulate | aiProcess_SortByPType;
        const aiScene* s = path ? imp.ReadFile(path, flags) : imp.ReadFileFromMemory(data, len, flags, hint);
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
            if (depth > 256 || total > 150000000) return;
            m = m * n->mTransformation;
            for (unsigned i = 0; i < n->mNumMeshes; i++) {
                const aiMesh* a = s->mMeshes[n->mMeshes[i]];
                idx.clear();
                for (unsigned f = 0; f < a->mNumFaces; f++)
                    if (a->mFaces[f].mNumIndices == 3) idx.insert(idx.end(), a->mFaces[f].mIndices, a->mFaces[f].mIndices + 3);
                if (idx.empty()) continue;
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
