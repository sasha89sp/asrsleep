/**
 * @license
 * SPDX-License-Identifier: Apache-2.0
 */

import React, { useState } from 'react';
import { Github, Upload, FolderArchive, CheckCircle2, ArrowRight, Code2, Sparkles, Terminal } from 'lucide-react';

export default function App() {
  const [activeTab, setActiveTab] = useState<'upload' | 'guide'>('upload');
  const [dragActive, setDragActive] = useState(false);
  const [uploadedFileName, setUploadedFileName] = useState<string | null>(null);

  const handleDrag = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.type === 'dragenter' || e.type === 'dragover') {
      setDragActive(true);
    } else if (e.type === 'dragleave') {
      setDragActive(false);
    }
  };

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setDragActive(false);
    if (e.dataTransfer.files && e.dataTransfer.files[0]) {
      const file = e.dataTransfer.files[0];
      setUploadedFileName(file.name);
    }
  };

  const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    if (e.target.files && e.target.files[0]) {
      setUploadedFileName(e.target.files[0].name);
    }
  };

  return (
    <div className="min-h-screen bg-slate-950 text-slate-100 flex flex-col font-sans">
      {/* Header */}
      <header className="border-b border-slate-800 bg-slate-900/60 backdrop-blur sticky top-0 z-10">
        <div className="max-w-6xl mx-auto px-6 h-16 flex items-center justify-between">
          <div className="flex items-center space-x-3">
            <div className="w-10 h-10 rounded-xl bg-gradient-to-tr from-indigo-500 to-violet-500 flex items-center justify-center shadow-lg shadow-indigo-500/20">
              <Github className="w-5 h-5 text-white" />
            </div>
            <div>
              <h1 className="font-semibold text-lg tracking-tight">GitHub Archive Sync</h1>
              <p className="text-xs text-slate-400">Upload your code archive & push to GitHub</p>
            </div>
          </div>
          <div className="flex items-center space-x-2">
            <button
              onClick={() => setActiveTab('upload')}
              className={`px-4 py-2 rounded-lg text-sm font-medium transition-colors ${
                activeTab === 'upload'
                  ? 'bg-indigo-600 text-white shadow-md shadow-indigo-600/30'
                  : 'text-slate-400 hover:text-white hover:bg-slate-800'
              }`}
            >
              Upload Archive
            </button>
            <button
              onClick={() => setActiveTab('guide')}
              className={`px-4 py-2 rounded-lg text-sm font-medium transition-colors ${
                activeTab === 'guide'
                  ? 'bg-indigo-600 text-white shadow-md shadow-indigo-600/30'
                  : 'text-slate-400 hover:text-white hover:bg-slate-800'
              }`}
            >
              How it works
            </button>
          </div>
        </div>
      </header>

      {/* Main Content */}
      <main className="flex-1 max-w-4xl w-full mx-auto px-6 py-12 flex flex-col justify-center">
        {activeTab === 'upload' ? (
          <div className="space-y-8">
            <div className="text-center space-y-3">
              <div className="inline-flex items-center space-x-2 px-3 py-1 rounded-full bg-indigo-500/10 text-indigo-400 text-xs font-medium border border-indigo-500/20">
                <Sparkles className="w-3.5 h-3.5" />
                <span>Ready to Sync</span>
              </div>
              <h2 className="text-3xl font-bold tracking-tight">Drop your project archive here</h2>
              <p className="text-slate-400 max-w-lg mx-auto text-sm">
                You can attach your .zip or .tar archive in the chat or drop it below. Once received, I will extract it into the workspace and you can publish it directly to GitHub using the button below.
              </p>
            </div>

            {/* Drop Zone */}
            <div
              onDragEnter={handleDrag}
              onDragLeave={handleDrag}
              onDragOver={handleDrag}
              onDrop={handleDrop}
              className={`border-2 border-dashed rounded-2xl p-10 text-center transition-all ${
                dragActive
                  ? 'border-indigo-500 bg-indigo-500/10'
                  : 'border-slate-800 bg-slate-900/40 hover:border-slate-700'
              }`}
            >
              <input
                type="file"
                id="file-upload"
                className="hidden"
                accept=".zip,.tar,.gz,.rar"
                onChange={handleFileChange}
              />
              <label
                htmlFor="file-upload"
                className="cursor-pointer flex flex-col items-center space-y-4"
              >
                <div className="w-16 h-16 rounded-2xl bg-slate-800/80 flex items-center justify-center text-indigo-400 shadow-inner">
                  {uploadedFileName ? (
                    <FolderArchive className="w-8 h-8 text-emerald-400" />
                  ) : (
                    <Upload className="w-8 h-8" />
                  )}
                </div>
                <div className="space-y-1">
                  <p className="font-medium text-base">
                    {uploadedFileName ? (
                      <span className="text-emerald-400 flex items-center justify-center space-x-2">
                        <CheckCircle2 className="w-5 h-5 inline" />
                        <span>{uploadedFileName} attached</span>
                      </span>
                    ) : (
                      <span>Click to upload or drag and drop</span>
                    )}
                  </p>
                  <p className="text-xs text-slate-500">ZIP, TAR, or other project archives</p>
                </div>
                {!uploadedFileName && (
                  <span className="px-4 py-2 bg-slate-800 hover:bg-slate-700 rounded-lg text-xs font-medium text-slate-300 transition-colors">
                    Browse files
                  </span>
                )}
              </label>
            </div>

            {/* Action Banner */}
            <div className="bg-gradient-to-r from-indigo-950/50 to-violet-950/50 border border-indigo-500/20 rounded-2xl p-6 flex flex-col md:flex-row items-center justify-between gap-4">
              <div className="flex items-start space-x-4">
                <div className="p-3 bg-indigo-500/20 rounded-xl text-indigo-400 mt-0.5">
                  <Github className="w-6 h-6" />
                </div>
                <div className="space-y-1">
                  <h3 className="font-semibold text-base">Ready to push to GitHub?</h3>
                  <p className="text-sm text-slate-400">
                    Click the GitHub button in the action panel above or below to connect your repository and publish your code instantly.
                  </p>
                </div>
              </div>
              <div className="flex items-center space-x-3 w-full md:w-auto">
                <div className="text-xs text-slate-400 bg-slate-900 px-3 py-2 rounded-lg border border-slate-800 flex items-center space-x-2">
                  <Terminal className="w-4 h-4 text-indigo-400" />
                  <span>Use the GitHub panel</span>
                </div>
              </div>
            </div>
          </div>
        ) : (
          <div className="space-y-8">
            <div className="space-y-2">
              <h2 className="text-2xl font-bold tracking-tight">How to publish your archive to GitHub</h2>
              <p className="text-slate-400 text-sm">
                Follow these simple steps to bring your project into this workspace and sync it with GitHub.
              </p>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-3 gap-6">
              <div className="bg-slate-900/50 border border-slate-800 rounded-2xl p-6 space-y-4">
                <div className="w-10 h-10 rounded-xl bg-indigo-500/10 text-indigo-400 flex items-center justify-center font-bold text-lg border border-indigo-500/20">
                  1
                </div>
                <h3 className="font-semibold text-lg">Send your archive</h3>
                <p className="text-slate-400 text-sm leading-relaxed">
                  Upload your archive file (.zip) directly in this chat or drag and drop it into the upload zone.
                </p>
              </div>

              <div className="bg-slate-900/50 border border-slate-800 rounded-2xl p-6 space-y-4">
                <div className="w-10 h-10 rounded-xl bg-indigo-500/10 text-indigo-400 flex items-center justify-center font-bold text-lg border border-indigo-500/20">
                  2
                </div>
                <h3 className="font-semibold text-lg">Workspace Integration</h3>
                <p className="text-slate-400 text-sm leading-relaxed">
                  I will unpack and structure your code into the workspace files so everything compiles and runs correctly.
                </p>
              </div>

              <div className="bg-slate-900/50 border border-slate-800 rounded-2xl p-6 space-y-4">
                <div className="w-10 h-10 rounded-xl bg-indigo-500/10 text-indigo-400 flex items-center justify-center font-bold text-lg border border-indigo-500/20">
                  3
                </div>
                <h3 className="font-semibold text-lg">Push to GitHub</h3>
                <p className="text-slate-400 text-sm leading-relaxed">
                  Use the GitHub sync action button to connect your GitHub account and push your repository in one click.
                </p>
              </div>
            </div>
          </div>
        )}
      </main>

      {/* Footer */}
      <footer className="border-t border-slate-800 py-6 text-center text-xs text-slate-500">
        GitHub Archive Workspace • Built for seamless code migration and publishing.
      </footer>
    </div>
  );
}
