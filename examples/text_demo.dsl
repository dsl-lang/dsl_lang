## Demo: core.text — NLP primitives for text preprocessing and analysis

let corpus = [
    "The quick brown fox jumps over the lazy dog",
    "The lazy dog slept all day in the sun",
    "Quick brown foxes are amazing animals",
    "Machine learning models learn from data"
]

# --- Tokenization and normalization ---
let tokens = text_tokenize(corpus[0])
show("Tokens: " + to_string(tokens))

let normalized = text_normalize(corpus[0])
show("Normalized: " + normalized)

# --- Stop word removal ---
let raw_tokens = text_tokenize(corpus[0])
let content_words = text_remove_stopwords(raw_tokens)
show("After removing stopwords: " + to_string(content_words))

# --- Porter stemming ---
let words = ["running", "jumps", "quickly", "foxes", "learning", "models"]
let stems = map(words, fn(w) -> text_stem(w))
show("Stems: " + to_string(stems))

# --- N-grams ---
let sentence_tokens = text_tokenize("the cat sat on the mat")
let bigrams = text_ngrams(sentence_tokens, 2)
show("Bigrams: " + to_string(bigrams))

let trigrams = text_ngrams(sentence_tokens, 3)
show("Trigram count: " + to_string(len(trigrams)))

# --- Bag of Words ---
let bow_result = text_bag_of_words(corpus)
let vocab = bow_result[0]
let count_matrix = bow_result[1]
show("Vocabulary size: " + to_string(len(vocab)))
show("Count matrix shape: " + to_string(tensor_shape(count_matrix)))

# --- TF-IDF ---
let tfidf_result = text_tfidf(corpus)
let tfidf_vocab = tfidf_result[0]
let tfidf_matrix = tfidf_result[1]
show("TF-IDF vocabulary: " + to_string(len(tfidf_vocab)) + " terms")
show("TF-IDF matrix shape: " + to_string(tensor_shape(tfidf_matrix)))

# --- Edit distance ---
let d1 = text_edit_distance("kitten", "sitting")
show("Edit distance(kitten, sitting): " + to_string(d1))

let d2 = text_edit_distance("algorithm", "altruistic")
show("Edit distance(algorithm, altruistic): " + to_string(d2))

# --- Cosine similarity between document vectors ---
let doc_a = [1.0, 0.5, 0.0, 1.0]
let doc_b = [0.9, 0.4, 0.1, 0.8]
let sim = text_cosine_similarity(doc_a, doc_b)
show("Cosine similarity: " + to_string(sim))

# --- Jaccard similarity between token sets ---
let set_a = ["cat", "dog", "fish"]
let set_b = ["dog", "fish", "bird"]
let jaccard = text_jaccard(set_a, set_b)
show("Jaccard similarity: " + to_string(jaccard))

# --- Sentence tokenization ---
let paragraph = "The model converged after 100 epochs. Training took 2 hours. Validation accuracy reached 94%."
let sentences = text_tokenize_sentences(paragraph)
show("Sentences: " + to_string(len(sentences)))
let i = 0
let n = len(sentences)
